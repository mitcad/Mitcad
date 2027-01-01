// SPDX-License-Identifier: MIT
//! Turning setups in the document (mitcad#1869; docs/cam.md "Turning"): a
//! setup whose machine is a lathe turns its bodies about the spindle axis
//! with the crate's turning (`mitcad_cam::turning`).
//!
//! - **The axis** is the work Z: the setup's axis reference (a cylindrical
//!   face, an axis), else the design's Z through the middle of the
//!   bodies. Z points away from the chuck; X is the radial direction of
//!   the section (the work X).
//! - **The work zero** is on the axis at the part's face (the bodies'
//!   highest work Z; also what a stock point gives), the stock's face, the
//!   part's back, or at the Z of the setup's picked point or flat face
//!   across the axis (mitcad#2761); that place has the Z of the lathe's
//!   Origin Z (0 when left out).
//! - **The profile** is the bodies' section by the plane through the axis
//!   and the work X, its half on the work X side: the outside from the
//!   face to the back, the bore from its mouth inwards.
//! - **The stock** is a bar round the profile grown by the setup's
//!   margins (side: the radius; top: the face; bottom: the back), or a
//!   stock body's profile, with the setup's bore.

#[allow(unused_imports)]
use crate::ops::*;

use std::f64::consts::{PI, TAU};

use serde_json::{Value, json};

use super::super::{Document, ModelError, invalid};
use super::{CamFailures, NO_MACHINE, hex, state, toolpath_json};
use crate::cam::engine::turning::TurnLimits;
use crate::cam::engine::turning::{
    self as turn, DrillOp, DrilledHole, FaceOp, FinishOp, GrooveOp, PartOp, RoughOp, ThreadOp,
    TurnMove, TurnPart, TurnPath, TurnSide, TurnSpindle, TurningProgram, TurningProgramOp,
    TurningTool,
};
use crate::cam::engine::{self, Move, SpindleDirection, Toolpath};
use crate::cam::outline::{self, Seg, WorkFrame};
use crate::cam::{
    CamInput, CamMachine, CamOperation, CamSetup, CamState, CamTool, CamValue, OperationKind,
    PointsProfile, PointsRow, SetupRef, Stock, ToolKind, ToolMaterial, TurnPeck, ValueKind,
    WcsOrigin,
};
use crate::datum::DatumPlane;
use crate::features::OccurrencePath;
use crate::features::geom_ref::GeomRef;
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::transform::Transform;
use mitcad_vec3::{cross, dot, norm, scale};

/// A Turn Drill's feed left out (mm/rev), by the tool: 1 % of a twist
/// drill's diameter, an indexable drill's 0.08, 2 % of a reamer's.
fn turn_drill_feed(tool: &CamTool) -> f64 {
    let d = tool.diameter;
    match tool.shape {
        ToolKind::Drill { point_angle } if point_angle >= 170.0 => 0.08,
        ToolKind::Reamer => (0.02 * d).clamp(0.05, 0.3),
        ToolKind::Drill { .. } => (0.01 * d).clamp(0.02, 0.2),
        _ => 0.05,
    }
}

/// A Turn Drill's surface speed left out (m/min at its diameter): an
/// indexable or a carbide drill's 80, a reamer's 8, else 20 (HSS).
fn turn_drill_speed(tool: &CamTool) -> f64 {
    let carbide = tool.tool_material == Some(ToolMaterial::Carbide);
    match tool.shape {
        ToolKind::Reamer => 8.0,
        // The spindle stops and turns back at the thread's end.
        ToolKind::Tap { .. } => 6.0,
        ToolKind::Drill { point_angle } if point_angle >= 170.0 => 80.0,
        _ if carbide => 60.0,
        _ => 20.0,
    }
}

/// Whether the tool taps on the spindle's axis.
fn taps(tool: &TurningTool) -> bool {
    matches!(tool.kind, turn::TurningToolKind::Tap { .. })
}

/// Refuses a hole on the axis down to `tip` (work Z) the tool is too short
/// for: its holder would run into the part.
fn holder_clear(part: &TurnPart, tool: &CamTool, tip: f64) -> Result<(), String> {
    if part.stock_face.max(part.face_z()) - tip > tool.length + 1e-9 {
        return Err(format!(
            "The hole is deeper than the tool sticks out of its holder ({} mm): the holder would run into the part.",
            engine::post::number(tool.length, 2)
        ));
    }
    Ok(())
}

/// A lathe setup's frame, part and stock at the marker.
#[derive(Debug, Clone)]
pub(crate) struct TurnFrame {
    /// Origin on the axis at the work zero, Z along the axis away from the
    /// chuck, X the section's radial direction.
    pub frame: WorkFrame,
    pub part: TurnPart,
    /// Where the stock ends towards the chuck (work Z).
    pub stock_back: f64,
    /// The tool change position: `[x (radius), z]`.
    pub change: [f64; 2],
    /// The setup has no bodies (mitcad#2766): `part` is the bar alone,
    /// and only points profiles give roughings and finishes a contour.
    pub bar_only: bool,
}

/// One turning operation as computed.
pub(crate) struct TurnComputed {
    pub id: u32,
    pub name: String,
    pub fingerprint: u128,
    /// None for a suppressed operation.
    pub result: Option<Result<TurningProgramOp, String>>,
}

/// What [`Document::compute_turning`] gives.
pub(crate) struct TurnRun<'a> {
    pub frame: Result<TurnFrame, String>,
    pub machine: &'a CamMachine,
    pub operations: Vec<TurnComputed>,
    /// The sub-spindle's hand-over (mitcad#2319), when the setup has one.
    pub hand_over: Option<Result<turn::HandOver, String>>,
}

/// An operation on the main spindle after the sub-spindle's (mitcad#2392):
/// refused at Generate, as the program cannot be written so.
pub(super) const MAIN_AFTER_SUB: &str =
    "It is on the main spindle after the sub-spindle's operations: move it before them.";

/// The operations of a lathe setup on the main spindle after its first on
/// the sub-spindle (mitcad#2392), suppressed ones left out: their ids.
pub(super) fn main_after_sub(setup: &CamSetup) -> Vec<u32> {
    let live = || setup.operations.iter().filter(|o| !o.suppressed);
    let Some(first) = live().position(|o| o.sub_spindle) else {
        return Vec::new();
    };
    live()
        .skip(first)
        .filter(|o| !o.sub_spindle)
        .map(|o| o.id)
        .collect()
}

/// A finish refused for an undercut deeper than its insert cuts
/// (mitcad#2503): the depths in words for the person, the deepest point of
/// the contour (`deep.at`, work `[x, z]` in `frame`) as its place, its Z in
/// the detail for agents.
fn too_deep_refusal(frame: &WorkFrame, deep: &turn::ops::TooDeep) -> String {
    let at = frame.to_model([deep.at[0], 0.0, deep.at[1]]);
    crate::notice::placed(
        deep.message(),
        crate::notice::NoticePlace::point(at),
        deep.detail(),
    )
}

/// The inverse of a placement's linear part (a placement is invertible).
fn inverse(linear: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let m = linear;
    let det = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
    let d = if det.abs() < 1e-300 { 1.0 } else { det };
    let c =
        |r0: usize, c0: usize, r1: usize, c1: usize| m[r0][c0] * m[r1][c1] - m[r0][c1] * m[r1][c0];
    [
        [c(1, 1, 2, 2) / d, -c(0, 1, 2, 2) / d, c(0, 1, 1, 2) / d],
        [-c(1, 0, 2, 2) / d, c(0, 0, 2, 2) / d, -c(0, 0, 1, 2) / d],
        [c(1, 0, 2, 1) / d, -c(0, 0, 2, 1) / d, c(0, 0, 1, 1) / d],
    ]
}

fn apply(m: &[[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|r| m[r][0] * v[0] + m[r][1] * v[1] + m[r][2] * v[2])
}

/// The plane through the axis, in a body's own coordinates.
fn local_plane(frame: &WorkFrame, placement: &Transform) -> DatumPlane {
    let inv = inverse(&placement.linear);
    let o = apply(
        &inv,
        [
            frame.origin[0] - placement.translation[0],
            frame.origin[1] - placement.translation[1],
            frame.origin[2] - placement.translation[2],
        ],
    );
    let x = apply(&inv, frame.x);
    let z = apply(&inv, frame.z);
    let n = cross(x, z);
    let length = norm(n).max(1e-300);
    DatumPlane::from_normal(o, scale(n, 1.0 / length), Some(x))
}

/// The frame the section's segments are read in: X radial, Y along the
/// axis, so that arcs in the section are arcs about its Z.
fn profile_frame(frame: &WorkFrame) -> WorkFrame {
    WorkFrame {
        origin: frame.origin,
        x: frame.x,
        y: frame.z,
        z: cross(frame.x, frame.z),
    }
}

/// An arc segment's centre and radius in the plane (`[x, y]`).
fn arc_of(seg: &Seg) -> ([f64; 2], f64) {
    let (a, b) = ([seg.a[0], seg.a[1]], [seg.b[0], seg.b[1]]);
    let c = [b[0] - a[0], b[1] - a[1]];
    let d = c[0].hypot(c[1]).max(1e-300);
    let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    let left = [-c[1] / d, c[0] / d];
    let h = d * (1.0 - seg.bulge * seg.bulge) / (4.0 * seg.bulge);
    let center = [mid[0] + left[0] * h, mid[1] + left[1] * h];
    (center, (a[0] - center[0]).hypot(a[1] - center[1]))
}

/// The segments' parts on the work X side of the axis (X at least zero).
fn half(segs: Vec<Seg>) -> Vec<Seg> {
    const EPS: f64 = 1e-9;
    let mut out = Vec::new();
    for seg in segs {
        let (ax, bx) = (seg.a[0], seg.b[0]);
        if ax >= -EPS
            && bx >= -EPS
            && (seg.bulge == 0.0 || {
                let (c, r) = arc_of(&seg);
                // An arc that bulges across the axis is split below.
                c[0] - r >= -EPS || !crosses_axis(&seg)
            })
        {
            out.push(seg);
            continue;
        }
        if seg.bulge == 0.0 {
            if ax <= EPS && bx <= EPS {
                continue;
            }
            let t = ax / (ax - bx);
            let p = [
                seg.a[0] + t * (seg.b[0] - seg.a[0]),
                seg.a[1] + t * (seg.b[1] - seg.a[1]),
                seg.a[2] + t * (seg.b[2] - seg.a[2]),
            ];
            let p = [0.0, p[1], p[2]];
            out.push(if ax > 0.0 {
                Seg {
                    a: seg.a,
                    b: p,
                    bulge: 0.0,
                }
            } else {
                Seg {
                    a: p,
                    b: seg.b,
                    bulge: 0.0,
                }
            });
            continue;
        }
        // An arc: split where it crosses the axis, keep the parts on the
        // positive side.
        let (c, r) = arc_of(&seg);
        let sweep = 4.0 * seg.bulge.atan();
        let a0 = (seg.a[1] - c[1]).atan2(seg.a[0] - c[0]);
        let along = |p: [f64; 2]| {
            let mut d = (p[1] - c[1]).atan2(p[0] - c[0]) - a0;
            if sweep > 0.0 {
                d = d.rem_euclid(TAU);
            } else {
                d = -((-d).rem_euclid(TAU));
            }
            d
        };
        let mut cuts: Vec<f64> = Vec::new();
        if r > c[0].abs() {
            let h = (r * r - c[0] * c[0]).sqrt();
            for y in [c[1] + h, c[1] - h] {
                let d = along([0.0, y]);
                if d.abs() > 1e-12 && d.abs() < sweep.abs() - 1e-12 {
                    cuts.push(d);
                }
            }
        }
        cuts.sort_by(|p, q| p.abs().total_cmp(&q.abs()));
        let mut bounds = vec![0.0];
        bounds.extend(cuts);
        bounds.push(sweep);
        let z = seg.a[2];
        let at = |d: f64| {
            let t = a0 + d;
            [c[0] + r * t.cos(), c[1] + r * t.sin(), z]
        };
        for w in bounds.windows(2) {
            let mid = at((w[0] + w[1]) / 2.0);
            if mid[0] <= EPS {
                continue;
            }
            let mut a = if w[0] == 0.0 { seg.a } else { at(w[0]) };
            let mut b = if w[1] == sweep { seg.b } else { at(w[1]) };
            if w[0] != 0.0 {
                a[0] = 0.0;
            }
            if w[1] != sweep {
                b[0] = 0.0;
            }
            out.push(Seg {
                a,
                b,
                bulge: ((w[1] - w[0]) / 4.0).tan(),
            });
        }
    }
    out
}

/// Whether an arc's sweep passes below X zero between its ends.
fn crosses_axis(seg: &Seg) -> bool {
    let (c, r) = arc_of(seg);
    if c[0] - r >= 0.0 {
        return false;
    }
    let sweep = 4.0 * seg.bulge.atan();
    let a0 = (seg.a[1] - c[1]).atan2(seg.a[0] - c[0]);
    // The angle of the arc's lowest X is PI.
    let mut d = PI - a0;
    if sweep > 0.0 {
        d = d.rem_euclid(TAU);
        d < sweep
    } else {
        d = -((-d).rem_euclid(TAU));
        d > sweep
    }
}

/// The outside and the bore of a half section: from the face (the
/// highest Z) the outside runs along the face outwards and on to the
/// back's outer corner, the bore the other way from the face's innermost
/// point. The section is drawn with the radius right and Z up, the
/// profiles with Z right and X up: each arc's bulge changes sign, so that
/// a concave fillet stays concave.
fn split_profile(contour: &engine::Contour) -> Result<(Vec<turn::PV>, Vec<turn::PV>), String> {
    let v = &contour.vertices;
    let n = v.len();
    if n < 2 {
        return Err("The bodies' section about the spindle axis is empty.".to_owned());
    }
    let tol = 1e-6;
    let z_max = v.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
    let z_min = v.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
    let pick = |z: f64, smallest: bool| {
        (0..n)
            .filter(|&i| (v[i].y - z).abs() < tol)
            .min_by(|&i, &j| {
                let o = v[i].x.total_cmp(&v[j].x);
                if smallest { o } else { o.reverse() }
            })
    };
    let start = pick(z_max, true).ok_or("The bodies have no face to turn.")?;
    let back_out = pick(z_min, false).ok_or("The bodies have no back to turn.")?;
    let back_in = pick(z_min, true).ok_or("The bodies have no back to turn.")?;
    // The step from vertex i in a direction, as (next, bulge).
    let step = |i: usize, forward: bool| -> Option<(usize, f64)> {
        if forward {
            if i + 1 < n {
                Some((i + 1, v[i].bulge))
            } else if contour.closed {
                Some((0, v[i].bulge))
            } else {
                None
            }
        } else if i > 0 {
            Some((i - 1, -v[i - 1].bulge))
        } else if contour.closed {
            Some((n - 1, -v[n - 1].bulge))
        } else {
            None
        }
    };
    let walk = |forward: bool, stop: usize| -> Vec<turn::PV> {
        let mut out = vec![turn::PV::new(v[start].x, v[start].y)];
        let mut i = start;
        for _ in 0..n {
            let Some((next, bulge)) = step(i, forward) else {
                break;
            };
            if let Some(last) = out.last_mut() {
                // The section's bulges turn counter-clockwise with the
                // radius right and Z up, a profile's with Z right and X
                // up (`turn::profile`): swapping the axes mirrors the
                // plane, so an arc's sense turns too (GitHub
                // mitcad/Mitcad#668). This is apart from the walk's own
                // reversal in `step`; both are needed.
                last.bulge = -bulge;
            }
            out.push(turn::PV::new(v[next].x, v[next].y));
            i = next;
            if i == stop || i == start {
                break;
            }
        }
        out
    };
    // The outside goes along the face outwards first.
    let outwards = |forward: bool| {
        step(start, forward).is_some_and(|(next, bulge)| {
            bulge == 0.0 && (v[next].y - z_max).abs() < tol && v[next].x > v[start].x
        })
    };
    let forward = if outwards(true) {
        true
    } else if outwards(false) {
        false
    } else {
        // No face along the axis: the outside is where X grows.
        step(start, true).is_some_and(|(next, _)| v[next].x >= v[start].x)
    };
    let outside = walk(forward, back_out);
    let inside = if v[start].x > tol {
        walk(!forward, back_in)
    } else {
        Vec::new()
    };
    Ok((outside, inside))
}

/// A fixed-size box (idea I6a) is a mill's stock.
pub(super) const ROUND_ON_LATHE: &str = "A lathe's stock is a bar already: choose Around the bodies and give its Bar Diameter and Bar Length, or a stock body, not a mill's Round bar.";
const FIXED_ON_LATHE: &str = "A lathe's stock is a bar: give its diameter and length, or a stock body, not a fixed-size box.";

/// Commands and queries of this file, on a document.
pub trait CamTurningCommands<K: Kernel> {
    /// The `cam_points_path` query (mitcad#2766): the contour a points
    /// profile's rows make on a lathe setup, as Points Profile draws it
    /// while its panel is open: the setup's `work` (as `cam_setups` gives
    /// it) and the contour as a toolpath's moves (a rapid to its start,
    /// then lines and arcs), or `{"error"}` in words. The design is
    /// unchanged.
    fn cam_points_path_json(
        &self,
        setup: &SetupRef,
        points: &[PointsRow],
    ) -> Result<Value, ModelError>;

    /// The `cam_turn_face` query (mitcad#2782): a face picked for Turn
    /// Threading in the setup's work coordinates (the sub-spindle's when
    /// `sub_spindle`), as its panel fills Z Start, Z End and X1 from it:
    /// the face's Z range (`z_start` towards the face, `z_end` towards the
    /// chuck) and its crest diameter (the largest outside, the smallest in
    /// a bore), measured as the generation measures a face for the values
    /// left out.
    fn cam_turn_face_json(
        &self,
        setup: &crate::cam::SetupRef,
        input: &CamInput,
        inside: bool,
        sub_spindle: bool,
    ) -> Result<Value, ModelError>;
}

impl<K: Kernel> CamTurningCommands<K> for Document<K> {
    fn cam_points_path_json(
        &self,
        setup: &SetupRef,
        points: &[PointsRow],
    ) -> Result<Value, ModelError> {
        let index = self.cam_setup_index(setup)?;
        let setup = &self.state().cam.setups[index];
        if !self.cam_on_lathe(setup) {
            return Err(invalid("Points profiles are for a setup on a lathe."));
        }
        let chain = match self.turn_rows_chain(points) {
            Ok(chain) => chain,
            Err(e) => return Ok(json!({"error": e})),
        };
        let mut moves = vec![TurnMove::Rapid {
            to: [chain[0].x, chain[0].z],
        }];
        moves.extend(turn::profile::chain_moves(&chain, 1.0));
        let path = TurnPath { moves, cycle: None };
        // A setup whose frame cannot be made yet keeps its profiles: its
        // `work` says why, and there is nowhere to draw the contour.
        Ok(json!({
            "work": Self::turn_frame_json(&self.turn_frame(setup)),
            "toolpath": Self::turn_view_path(&path),
        }))
    }

    fn cam_turn_face_json(
        &self,
        setup: &crate::cam::SetupRef,
        input: &CamInput,
        inside: bool,
        sub_spindle: bool,
    ) -> Result<Value, ModelError> {
        let index = self.cam_setup_index(setup)?;
        let setup = &self.state().cam.setups[index];
        if !self.cam_on_lathe(setup) {
            return Err(invalid("The setup is not on a lathe."));
        }
        let mut tf = self.turn_frame(setup).map_err(invalid)?;
        if sub_spindle {
            tf = self.turn_sub_frame(setup, &tf).map_err(invalid)?;
        }
        // The thread the model has on it (mitcad#7221). A modelled one's
        // faces are helical: its own ends and diameter in place of theirs.
        let thread = self.cam_threads_picked(input).into_iter().next();
        let told = thread.as_ref().map(|thread| thread.turn_json(&tf.frame));
        let modelled = thread.is_some_and(|thread| thread.thread.modelled);
        let mut answer = match (self.turn_face_extent(&tf, input, inside), &told) {
            (_, Some(told)) if modelled => json!({
                "z_start": told["z_start"], "z_end": told["z_end"], "diameter": told["diameter"],
            }),
            (extent, _) => {
                let (z, x) = extent.map_err(invalid)?;
                json!({"z_start": z[1], "z_end": z[0], "diameter": 2.0 * x})
            }
        };
        if let Some(told) = told {
            answer["thread"] = told;
        }
        Ok(answer)
    }
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamTurningOps<K: Kernel> {
    /// The bodies' half section about the axis of `frame` in (radius, Z),
    /// chained.
    fn turn_section(
        &self,
        bodies: &[(BodyUid, Transform)],
        frame: &WorkFrame,
    ) -> Result<Vec<outline::Chain>, String>;

    /// The section's outside and bore, spun about the axis of `frame`
    /// when the setup asks for it (mitcad#2629, `LatheSetup::spun_target`):
    /// the bodies' meshes (in work coordinates) widen the outside and
    /// narrow the bore wherever a feature off the section's plane reaches
    /// beyond them ([`turn::spun::spun`]); as they are otherwise. The
    /// bodies are left as they are, for the live tools.
    fn turn_spun(
        &self,
        setup: &CamSetup,
        bodies: &[(BodyUid, Transform)],
        frame: &WorkFrame,
        outside: Vec<turn::PV>,
        inside: Vec<turn::PV>,
    ) -> Result<(Vec<turn::PV>, Vec<turn::PV>), String>;

    /// The chain of a points profile's rows (mitcad#2766; radii, X given
    /// as diameters), its values evaluated with the design's parameters;
    /// what cannot be made in words, with the row.
    fn turn_rows_chain(&self, points: &[PointsRow]) -> Result<Vec<turn::PV>, String>;

    /// A points profile's chain, what cannot be made in words with the
    /// profile's name.
    fn turn_points_chain(&self, profile: &PointsProfile) -> Result<Vec<turn::PV>, String>;

    /// The part a roughing or finishing on `side` follows (mitcad#2766):
    /// the frame's, or with the points profile `id` of the setup in place
    /// of that side's contour, and the Z the profile starts at when that
    /// is behind the part's face. Such a profile has the stock's surface
    /// in front of it, and its start is the operation's limit towards the
    /// face ([`Self::turn_from_start`]): the stock in front is left and
    /// the tool goes in there as at `limit_from` (mitcad#2629). A setup
    /// without bodies refuses the model's contour.
    fn turn_profiled_part(
        &self,
        tf: &TurnFrame,
        side: TurnSide,
        id: Option<u32>,
        profiles: &[PointsProfile],
    ) -> Result<(TurnPart, Option<f64>), String>;

    /// The part the simulation compares the turned stock with: the
    /// frame's; in a setup without bodies (mitcad#2766) the bar with the
    /// contour of the last finish on the main spindle following a points
    /// profile on each side, else of the last such roughing, else the
    /// bar's own.
    fn turn_target_part(&self, setup: &CamSetup, tf: &TurnFrame) -> TurnPart;

    /// The holes the main spindle's Turn Drills make in a bar without
    /// bodies are its part's: put into `part`'s inside where they are
    /// deeper than it is (alone where it has none), so that the simulation
    /// does not read them as cut into.
    fn turn_add_drilled(&self, setup: &CamSetup, tf: &TurnFrame, part: &mut TurnPart);

    /// An operation's limits with a profile's start behind the face as
    /// its limit towards the face (mitcad#2766): the nearer of the two to
    /// the chuck when the operation has one.
    fn turn_from_start(limits: TurnLimits, start: Option<f64>) -> TurnLimits;

    /// A lathe setup's frame, part and stock at the marker.
    fn turn_frame(&self, setup: &CamSetup) -> Result<TurnFrame, String>;

    /// The tool change position: the setup's, else 50 mm clear of the
    /// stock's diameter and its face.
    fn turn_change(
        &self,
        lathe: &crate::cam::LatheSetup,
        stock_radius: f64,
        stock_face: f64,
    ) -> Result<[f64; 2], String>;

    /// A lathe setup without bodies (mitcad#2766): the bar alone, for
    /// roughings and finishes that follow points profiles. Everything is
    /// given explicitly: the spindle axis (`wcs.z`, an axis, else the
    /// design's Z), the work zero on it (`wcs.origin` a point, else where
    /// the axis passes the design's origin, or the axis's own point) and
    /// the bar (its diameter and length, `lathe.stock_diameter` and
    /// `stock_length`, its face the top margin in front of the work zero;
    /// or a stock body). The part is the bar from the work zero towards
    /// the chuck: facing cuts the stock in front of the zero.
    fn turn_frame_bar_only(
        &self,
        setup: &CamSetup,
        axes: WorkFrame,
        axis_point: Option<[f64; 3]>,
    ) -> Result<TurnFrame, String>;

    /// A lathe's picked work zero: a point (a vertex, a sketch point, a
    /// circular edge's centre), or a flat face across the spindle axis
    /// `z`, whose plane gives the Z.
    fn turn_zero_point(
        &self,
        at: &GeomRef,
        occurrence: &OccurrencePath,
        z: [f64; 3],
    ) -> Result<[f64; 3], String>;

    /// The Z range and the radius (the largest, or the smallest when
    /// `smallest`) of a face's trace in the section.
    fn turn_face_extent(
        &self,
        tf: &TurnFrame,
        input: &CamInput,
        smallest: bool,
    ) -> Result<([f64; 2], f64), String>;

    /// A Turn Roughing's or Turn Finishing's limits along Z (mitcad#2629):
    /// its `limit_from` and `limit_to`, and how steeply the tool goes down
    /// into the stock at the limit towards the face: as it plunges into
    /// undercuts (`plunge`, degrees), else as steeply as its insert's back
    /// angle allows (less `PLUNGE_CLEARANCE`). A tool without its insert
    /// and holder has no known room behind its nose (mitcad#2760, GitHub
    /// mitcad/Mitcad#837): 0, which the limit towards the face refuses in
    /// words rather than send it straight down, where the edge behind its
    /// nose could cut the stock in front of the limit. Roughing, finishing
    /// and the finish's check after the roughings all take it from here.
    fn turn_limits(
        &self,
        op: &CamOperation,
        tool: &crate::cam::CamTool,
        plunge: f64,
    ) -> Result<TurnLimits, String>;

    /// An operation's X limit (GitHub mitcad/Mitcad#834): `limit_x`, a
    /// diameter, as the radius the engine takes.
    fn turn_limit_x(&self, op: &CamOperation) -> Result<Option<f64>, String>;

    /// A Turn Roughing's engine operation, tool and limits, from the
    /// operation whose kind has `side` and `plunge`: for the roughing
    /// itself and for the finishes after it (mitcad#2549, limits
    /// mitcad#2629).
    fn turn_rough_op(
        &self,
        machine: &CamMachine,
        op: &CamOperation,
        side: TurnSide,
        plunge: crate::cam::Plunge,
    ) -> Result<(RoughOp, TurningTool, TurnLimits), String>;

    /// A Turn Drill's engine operation and tool: for the drilling itself
    /// and for the borings after it, which start in its hole.
    fn turn_drill_op(
        &self,
        tf: &TurnFrame,
        machine: &CamMachine,
        op: &CamOperation,
    ) -> Result<(DrillOp, TurningTool), String>;

    /// What to look at before the drillings on center run (mitcad#6477), by
    /// operation: a spindle that turns counterclockwise, which pushes a
    /// right-hand drill backwards into the part, and a drill that comes out
    /// behind the stock, inside the chuck. Neither keeps the drilling from
    /// being made or written: left-hand drills exist, and what is in the
    /// chuck's bore is not known here.
    fn turn_drill_warnings(&self, setup: &CamSetup, run: &TurnRun<'_>) -> Vec<(u32, String)>;

    /// A Turn Drill's tapping: the engine's operation. The depth is where
    /// the tap's end gets; left out, through the part's own bore.
    fn turn_tap_op(
        &self,
        tf: &TurnFrame,
        op: &CamOperation,
        tool: &CamTool,
    ) -> Result<turn::TapOp, String>;

    /// What to look at before a tapping runs: no hole on the axis before
    /// it in the setup, or one too narrow or not deep enough for the tap.
    /// The stock's own bore and a boring before it are holes too. It never
    /// keeps the tapping from being made or written. `drill`: the diameter
    /// the tap wants its hole drilled to, as the tapping was made with
    /// ([`Self::turn_tap_in_hole`]).
    fn turn_tap_warning(
        &self,
        tf: &TurnFrame,
        machine: &CamMachine,
        setup: &CamSetup,
        op: &CamOperation,
        drill: f64,
    ) -> Option<String>;

    /// A tapping on center as made, its tap with the tap drill of the
    /// thread it cuts: that of a taper pipe thread of its size on the axis
    /// (mitcad#7230), for the warning and the simulated hole. Every other
    /// operation is as it was made.
    fn turn_tap_in_hole(
        &self,
        setup: &CamSetup,
        tf: &TurnFrame,
        machine: &CamMachine,
        op: &CamOperation,
        made: TurningProgramOp,
    ) -> TurningProgramOp;

    /// [`Self::turn_tap_warning`] of each tapping that was made, with its
    /// id.
    fn turn_tap_warnings(&self, setup: &CamSetup, run: &TurnRun<'_>) -> Vec<(u32, String)>;

    /// The operations whose bar goes into a bore narrower than its tool's
    /// smallest bore, or, of an inside grooving or threading tool without
    /// one, than its bar is thick (a boring bar's is refused by its
    /// operation), with their ids: the bore as the operations before leave
    /// it ([`turn::bores_entered`]). They are made and written all the same.
    fn turn_bore_warnings(&self, run: &TurnRun<'_>) -> Vec<(u32, String)>;

    /// What to look at before a lathe program runs: its tappings' holes and
    /// its bars' bores, in the operations' order.
    fn turn_hole_warnings(&self, setup: &CamSetup, run: &TurnRun<'_>) -> Vec<(u32, String)>;

    /// The tappings on center that end inside the stock where the control
    /// taps with G33.1, each with what that does past its end.
    fn turn_tap_runs_on(setup: &CamSetup, run: &TurnRun<'_>) -> Vec<(u32, String)>;

    /// The setup's frame as a boring starts from it: its part with the
    /// hole the Turn Drills among `earlier` left on its spindle, where one
    /// is deep enough for the moves `cut` makes ([`turn::in_drilled`]).
    fn turn_in_drilled(
        &self,
        tf: &TurnFrame,
        machine: &CamMachine,
        op: &CamOperation,
        earlier: &[&CamOperation],
        cut: impl Fn(&TurnFrame) -> Result<TurnPath, String>,
    ) -> Result<TurnFrame, String>;

    /// One turning operation's toolpath and its program entry; `earlier`
    /// the setup's operations before it that run (not suppressed, not
    /// refused for their place), for a finish into undercuts after a
    /// roughing (mitcad#2549).
    fn turn_compute_operation(
        &self,
        tf: &TurnFrame,
        machine: &CamMachine,
        op: &CamOperation,
        earlier: &[&CamOperation],
        profiles: &[PointsProfile],
    ) -> Result<TurningProgramOp, String>;

    /// Computes a lathe setup's operations (all, or those of `only`).
    fn compute_turning(
        &self,
        index: usize,
        only: Option<&[u32]>,
    ) -> Result<TurnRun<'_>, ModelError>;

    /// The sub-spindle's work coordinates of a lathe setup (mitcad#2319):
    /// the setup's frame turned round about its X at the part's back (the
    /// zero there, Z away from the sub-spindle's chuck), the part's
    /// section in it, the stock from where the main spindle's parting off
    /// cut it (the last operation before the first on the sub-spindle,
    /// else the stock's back) to the part's face.
    fn turn_sub_frame(&self, setup: &CamSetup, tf: &TurnFrame) -> Result<TurnFrame, String>;

    /// A lathe setup's hand-over to the sub-spindle with its defaults
    /// (mitcad#2319, [`crate::cam::HandOverSetup`]).
    fn turn_hand_over(
        &self,
        tf: &TurnFrame,
        h: &crate::cam::HandOverSetup,
    ) -> Result<turn::HandOver, String>;

    /// The program of a computed lathe setup; refused when an operation
    /// failed.
    fn turn_program(setup: &CamSetup, run: &TurnRun<'_>) -> Result<TurningProgram, String>;

    /// The lathe check's findings of a program, when the setup has the
    /// work zero's machine position.
    fn turn_findings(&self, setup: &CamSetup, run: &TurnRun<'_>, program: &TurningProgram)
    -> Value;

    /// Where a lathe setup's work zero and its chuck's jaws' face are on
    /// the machine, when the setup has the work zero's machine position.
    fn turn_placement(
        &self,
        setup: &CamSetup,
        run: &TurnRun<'_>,
    ) -> Option<turn::check::TurnPlacement>;

    /// A turning toolpath for the view: its moves in work coordinates in
    /// the section's plane (X radial, Y zero, Z along the axis), arcs as
    /// short lines; feeds per revolution.
    fn turn_view_path(path: &TurnPath) -> Toolpath;

    /// [`Self::turn_view_path`] with each view move's source move: its
    /// index in `path.moves`, an arc's short lines all the arc's
    /// (Simulate's Next Move and move count, mitcad#3629).
    fn turn_view_moves(path: &TurnPath) -> (Toolpath, Vec<usize>);

    /// What Simulate reads beside a lathe operation's view moves
    /// (mitcad#3629): `source_moves` (each view move's source move),
    /// `work_offset` (1 to 6 for G54 to G59: the hand-over's on the
    /// sub-spindle (`sub`), else the setup's) and, where the view's moves
    /// were turned round onto the part where it was, the moves as the
    /// program has them in the sub-spindle's work coordinates (`work`, the
    /// view's before that: `work_toolpath`); without `moves` only the
    /// work offset.
    fn turn_readout_json(
        value: &mut Value,
        setup: &CamSetup,
        run: &TurnRun<'_>,
        sub: bool,
        work: Option<Toolpath>,
        source: Vec<usize>,
        moves: bool,
    );

    /// A lathe setup's frame as JSON (model coordinates): the milling
    /// setups' fields, the stock as a box about the axis, and the turned
    /// part's profile.
    fn turn_frame_json(frame: &Result<TurnFrame, String>) -> Value;

    /// `cam_generate` of a lathe setup: records the fingerprints in `cam`
    /// and gives the setup's entry.
    fn generate_turning(&self, index: usize, cam: &mut CamState) -> Result<Value, ModelError>;

    /// `cam_toolpaths` of a lathe setup. Without `moves` (mitcad#6622) no
    /// list of moves is written: the drawn moves' number, neither the
    /// path they come from nor the lists that go with them, no findings.
    fn turning_toolpaths_json(
        &self,
        index: usize,
        operations: Option<&[u32]>,
        moves: bool,
    ) -> Result<Value, ModelError>;

    /// `cam_post` of a lathe setup: the program in its turning dialect,
    /// checked by reading it back. With `selection` (mitcad#2806), only
    /// those operations, each computed after the setup's earlier ones as
    /// in the whole setup; refused for a setup that hands its part over
    /// to the sub-spindle.
    fn turning_post_json(
        &self,
        index: usize,
        dialect: Option<&str>,
        units: Option<engine::Units>,
        selection: Option<&super::PostSelection>,
    ) -> Result<Value, ModelError>;

    /// The fixed zones, the zones moving with the sub-spindle and the
    /// turret's body as Simulate draws them per operation (its id,
    /// mitcad#2412): `(zones, turret)`; the fixed zones only with the work
    /// zero's machine place.
    fn turn_drawn_json(
        setup: &CamSetup,
        machine: &engine::Machine,
        program: &TurningProgram,
        ids: &[u32],
    ) -> (Vec<Value>, Vec<Value>);

    /// `cam_simulate` of a lathe setup: the turned stock's section (radii
    /// per Z, `step` apart), the material left over the part and the
    /// rapids that cut.
    fn turning_simulate_json(
        &self,
        index: usize,
        resolution: Option<f64>,
        tolerance: Option<f64>,
    ) -> Result<Value, ModelError>;
}

impl<K: Kernel> CamTurningOps<K> for Document<K> {
    fn turn_section(
        &self,
        bodies: &[(BodyUid, Transform)],
        frame: &WorkFrame,
    ) -> Result<Vec<outline::Chain>, String> {
        let pf = profile_frame(frame);
        let mut segs = Vec::new();
        for (body, placement) in bodies {
            let Some(shape) = self.body_shape(*body) else {
                return Err(
                    "A body of the setup is not in the design at the timeline marker.".to_owned(),
                );
            };
            let plane = local_plane(frame, placement);
            let curves: Vec<crate::Curve3> = self
                .kernel()
                .section_curves(shape, None, &plane)
                .map_err(|_| "The bodies cannot be cut through the spindle axis.".to_owned())?
                .into_iter()
                .map(|c| c.curve)
                .collect();
            segs.extend(Self::cam_curve_segments(&curves, placement, &pf));
        }
        Ok(outline::chains(half(segs)))
    }

    fn turn_spun(
        &self,
        setup: &CamSetup,
        bodies: &[(BodyUid, Transform)],
        frame: &WorkFrame,
        outside: Vec<turn::PV>,
        inside: Vec<turn::PV>,
    ) -> Result<(Vec<turn::PV>, Vec<turn::PV>), String> {
        if !setup.lathe.as_ref().is_some_and(|l| l.spun_target) {
            return Ok((outside, inside));
        }
        let tolerance = crate::exchange::MeshTolerance {
            deviation: super::CAM_SURFACE_DEVIATION,
            angle: 10.0_f64.to_radians(),
            face_triangles: 0,
            max_edge: 0.0,
        };
        let mut triangles: Vec<turn::spun::Triangle> = Vec::new();
        for (body, placement) in bodies {
            let shape = self.body_shape(*body).ok_or_else(|| {
                "A body of the setup is not in the design at the timeline marker.".to_owned()
            })?;
            let mesh = self
                .kernel()
                .triangle_mesh(shape, &tolerance)
                .map_err(|_| {
                    "A body of the setup cannot be meshed for its spun target.".to_owned()
                })?;
            let work: Vec<[f64; 3]> = mesh
                .vertices
                .iter()
                .map(|p| frame.to_work(placement.apply_point(*p)))
                .collect();
            triangles.extend(mesh.triangles.iter().filter_map(|t| {
                let corner = |i: u32| work.get(i as usize).copied();
                Some([corner(t[0])?, corner(t[1])?, corner(t[2])?])
            }));
        }
        let spun = turn::spun::spun(&outside, &inside, &triangles, super::CAM_SURFACE_DEVIATION);
        Ok((spun.outside, spun.inside))
    }

    fn turn_rows_chain(&self, points: &[PointsRow]) -> Result<Vec<turn::PV>, String> {
        let rows = points
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let value = |v: &Option<CamValue>, kind: ValueKind| {
                    self.cam_value(v, kind)
                        .map_err(|e| format!("Point {}: {e}", i + 1))
                };
                let corner = value(&r.corner, ValueKind::Length)?
                    .filter(|c| *c != 0.0)
                    .map(|c| {
                        if r.chamfer {
                            turn::Corner::Chamfer(c)
                        } else {
                            turn::Corner::Radius(c)
                        }
                    });
                Ok(turn::ProfilePoint {
                    x: value(&r.x, ValueKind::Length)?.map(|d| d / 2.0),
                    z: value(&r.z, ValueKind::Length)?,
                    angle: value(&r.angle, ValueKind::Angle)?,
                    corner,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        turn::points_chain(&rows)
    }

    fn turn_points_chain(&self, profile: &PointsProfile) -> Result<Vec<turn::PV>, String> {
        self.turn_rows_chain(&profile.points)
            .map_err(|e| format!("Points profile {}: {e}", profile.name))
    }

    fn turn_profiled_part(
        &self,
        tf: &TurnFrame,
        side: TurnSide,
        id: Option<u32>,
        profiles: &[PointsProfile],
    ) -> Result<(TurnPart, Option<f64>), String> {
        let part = &tf.part;
        let Some(id) = id else {
            if tf.bar_only {
                return Err(
                    "The setup has no bodies to turn: choose a points profile as the operation's geometry."
                        .to_owned(),
                );
            }
            return Ok((part.clone(), None));
        };
        let profile = profiles.iter().find(|p| p.id == id).ok_or_else(|| {
            "The operation's points profile is no longer in the setup: choose another geometry."
                .to_owned()
        })?;
        let mut chain = self.turn_points_chain(profile)?;
        let first = chain[0].z;
        let face = part.face_z();
        let mut start = None;
        if first < face - 1e-6 {
            let surface = match side {
                TurnSide::Outside => part.stock_radius,
                TurnSide::Inside => part.stock_inner_radius,
            };
            chain.splice(
                0..0,
                [turn::PV::new(surface, face), turn::PV::new(surface, first)],
            );
            start = Some(first);
        }
        let mut with = part.clone();
        match side {
            TurnSide::Outside => with.outside = chain,
            TurnSide::Inside => with.inside = chain,
        }
        with.validate()
            .map_err(|e| format!("Points profile {}: {e}", profile.name))?;
        Ok((with, start))
    }

    fn turn_target_part(&self, setup: &CamSetup, tf: &TurnFrame) -> TurnPart {
        let mut part = tf.part.clone();
        if !tf.bar_only {
            return part;
        }
        let profiles = setup
            .lathe
            .as_ref()
            .map_or(&[][..], |l| l.profiles.as_slice());
        for side in [TurnSide::Outside, TurnSide::Inside] {
            let last = |finish: bool| {
                setup
                    .operations
                    .iter()
                    .rev()
                    .filter(|o| !o.suppressed && !o.sub_spindle)
                    .find_map(|o| {
                        let followed = o.turning.as_ref().and_then(|t| t.profile)?;
                        match &o.kind {
                            OperationKind::TurnFinish { side: s, .. } if finish && *s == side => {
                                Some(followed)
                            }
                            OperationKind::TurnRough { side: s, .. } if !finish && *s == side => {
                                Some(followed)
                            }
                            _ => None,
                        }
                    })
            };
            let Some(id) = last(true).or_else(|| last(false)) else {
                continue;
            };
            if let Ok((with, _)) = self.turn_profiled_part(tf, side, Some(id), profiles) {
                match side {
                    TurnSide::Outside => part.outside = with.outside,
                    TurnSide::Inside => part.inside = with.inside,
                }
            }
        }
        self.turn_add_drilled(setup, tf, &mut part);
        // A bore profile ends where the boring ends; behind it, to the
        // part's back, the tube's own bore is the part's (mitcad#2816):
        // compared with nothing there, the bore would read as cut into.
        let back = part.back_z();
        let bore = part.stock_inner_radius;
        if bore > 0.0
            && let Some(last) = part.inside.last_mut()
            && last.z > back + 1e-9
        {
            last.bulge = 0.0;
            let last = *last;
            if (last.x - bore).abs() > 1e-9 {
                part.inside.push(turn::PV::new(bore, last.z));
            }
            part.inside.push(turn::PV::new(bore, back));
        }
        part
    }

    fn turn_add_drilled(&self, setup: &CamSetup, tf: &TurnFrame, part: &mut TurnPart) {
        let Some(machine) = setup
            .machine
            .as_deref()
            .and_then(|m| self.state().cam.machine(m))
        else {
            return;
        };
        // Each hole's radius, its full diameter's Z, its tip's radius and Z;
        // the widest first.
        let mut holes: Vec<[f64; 4]> = setup
            .operations
            .iter()
            .filter(|o| !o.suppressed && !o.sub_spindle)
            .filter(|o| matches!(o.kind, OperationKind::TurnDrill { .. }))
            .filter_map(|o| self.turn_drill_op(tf, machine, o).ok())
            .filter_map(|(d, tool)| {
                let turn::TurningToolKind::Drill { tip_diameter, .. } = tool.kind else {
                    return None;
                };
                let hole = d.hole(&tf.part, &tool).ok()??;
                Some([
                    hole.radius,
                    hole.z,
                    0.5 * tip_diameter,
                    d.tip_z(&tool).ok()?,
                ])
            })
            .filter(|h| h[0] > tf.part.stock_inner_radius && h[1] < tf.part.face_z())
            .collect();
        holes.sort_by(|a, b| b[0].total_cmp(&a[0]));
        for [radius, z, flat, tip] in holes {
            let from = match part.inside.last() {
                None => {
                    let face = part.face_z();
                    if let Some(first) = part.outside.first_mut() {
                        first.x = first.x.max(radius);
                    }
                    part.inside.push(turn::PV::new(radius, face));
                    face
                }
                Some(last) => last.z,
            };
            if tip >= from - 1e-9 {
                continue;
            }
            // Only its point goes below the floor before it: from the
            // point's width there.
            let (radius, z) = if z < from {
                (radius, z)
            } else {
                (flat + (radius - flat) * (from - tip) / (z - tip), from)
            };
            // The floor before it ends at the hole's side.
            while part.inside.len() > 1
                && part
                    .inside
                    .last()
                    .is_some_and(|v| v.x < radius && (v.z - from).abs() < 1e-9)
                && part.inside[part.inside.len() - 2].z <= from + 1e-9
            {
                part.inside.pop();
            }
            if let Some(last) = part.inside.last_mut()
                && last.x < radius
            {
                last.x = radius;
            }
            for v in [
                turn::PV::new(radius, from),
                turn::PV::new(radius, z),
                turn::PV::new(flat, tip),
                turn::PV::new(0.0, tip),
            ] {
                let same = part
                    .inside
                    .last()
                    .is_some_and(|l| (l.x - v.x).hypot(l.z - v.z) < 1e-9);
                if !same {
                    part.inside.push(v);
                }
            }
        }
    }

    fn turn_from_start(mut limits: TurnLimits, start: Option<f64>) -> TurnLimits {
        if let Some(f) = start {
            limits.from = Some(limits.from.map_or(f, |z| z.min(f)));
        }
        limits
    }

    fn turn_frame(&self, setup: &CamSetup) -> Result<TurnFrame, String> {
        let params = self.parameters();
        let length = |v: &CamValue| v.evaluate(params, ValueKind::Length);
        let bodies = self.cam_setup_bodies(setup)?;
        // The axis: its direction and a point on it.
        let (z, axis_point) = match &setup.wcs.z {
            None => ([0.0, 0.0, 1.0], None),
            Some(reference) => {
                let placement =
                    self.cam_placement(self.cam_ref_owner(reference), &setup.wcs.z_occurrence)?;
                match self.cam_axis(reference) {
                    Some(axis) => (
                        placement.apply_vector(axis.direction),
                        Some(placement.apply_point(axis.origin)),
                    ),
                    None => {
                        let (z, _) = self
                            .cam_direction(reference, &setup.wcs.z_occurrence, true)
                            .ok_or_else(|| {
                                "The spindle axis cannot be found: pick a cylindrical face or an axis."
                                    .to_owned()
                            })?;
                        (z, None)
                    }
                }
            }
        };
        let length_z = norm(z);
        if length_z < 1e-12 {
            return Err(
                "The spindle axis cannot be found: pick a cylindrical face or an axis.".to_owned(),
            );
        }
        // Reverse Z (mitcad#2763): the part turned from its other end. The
        // axis's direction is decided here, before the frame, the part's
        // box, the section, the work zero and the stock are derived from
        // it, so the front (the default zero, the top margin) is the end
        // that was the back, and the paths, the program and the
        // simulation all see the same reversed part.
        let reverse = setup.lathe.as_ref().is_some_and(|l| l.reverse_z);
        let z = scale(z, if reverse { -1.0 } else { 1.0 } / length_z);
        let hint = match &setup.wcs.x {
            Some(reference) => Some(
                self.cam_direction(reference, &setup.wcs.x_occurrence, false)
                    .ok_or_else(|| {
                        "The work X cannot be found: pick a straight edge or an axis.".to_owned()
                    })?
                    .0,
            ),
            None => Some([1.0, 0.0, 0.0]),
        };
        let plane = DatumPlane::from_normal([0.0; 3], z, hint);
        let axes = WorkFrame {
            origin: [0.0; 3],
            x: plane.x_axis,
            y: plane.y_axis,
            z,
        };
        // No bodies (mitcad#2766): the bar alone, for points profiles.
        if bodies.is_empty() {
            return self.turn_frame_bar_only(setup, axes, axis_point);
        }
        let (lo, hi) = self
            .cam_box(&bodies, &axes)
            .ok_or_else(|| "The setup has no bodies to turn.".to_owned())?;
        let on_axis = match axis_point {
            Some(p) => axes.to_work(p),
            None => [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, hi[2]],
        };
        // The part's front for now: the lathe's own work zeros and Origin Z
        // move it along the axis once the part and stock are known.
        let zero_z = match &setup.wcs.origin {
            WcsOrigin::Point { at, occurrence } => {
                axes.to_work(self.turn_zero_point(at, occurrence, z)?)[2]
            }
            WcsOrigin::Stock { .. }
            | WcsOrigin::Model { .. }
            | WcsOrigin::PartFront
            | WcsOrigin::StockFront
            | WcsOrigin::PartBack => hi[2],
        };
        let frame = WorkFrame {
            origin: axes.to_model([on_axis[0], on_axis[1], zero_z]),
            ..axes
        };
        let chains = self.turn_section(&bodies, &frame)?;
        let widest =
            |c: &outline::Chain| c.contour.vertices.iter().map(|v| v.x).fold(0.0, f64::max);
        let chain = chains
            .iter()
            .max_by(|a, b| widest(a).total_cmp(&widest(b)))
            .ok_or_else(|| {
                "The bodies do not reach the spindle axis's plane: pick the axis they turn about."
                    .to_owned()
            })?;
        let (outside, inside) = split_profile(&chain.contour)?;
        // Spun about the axis when the setup asks for it (mitcad#2629).
        let (mut outside, mut inside) = self.turn_spun(setup, &bodies, &frame, outside, inside)?;
        let face = outside.first().map_or(0.0, |v| v.z);
        let back = outside.last().map_or(0.0, |v| v.z);
        let radius = outside.iter().map(|v| v.x).fold(0.0, f64::max);
        let lathe = setup.lathe.clone().unwrap_or_default();
        let (stock_radius, stock_face, stock_back) = match &setup.stock {
            // A bar of a given size (mitcad#2550): its diameter in place of
            // the side margin, its length from the stock's face (the top
            // margin in front of the part's face) towards the chuck in
            // place of the bottom margin; each margin where its size is
            // left out. A stock body keeps its own size.
            Stock::Fixed { .. } => return Err(FIXED_ON_LATHE.to_owned()),
            Stock::Round { .. } => return Err(ROUND_ON_LATHE.to_owned()),
            Stock::AroundBodies { side, top, bottom } => {
                let stock_face = face + length(top)?;
                let mm = |v: f64| (v * 1000.0).round() / 1000.0;
                let stock_radius = match &lathe.stock_diameter {
                    Some(v) => {
                        let bar = length(v)?;
                        if bar / 2.0 < radius - 1e-9 {
                            return Err(format!(
                                "The bar ({bar} mm) is thinner than the part ({part} mm).",
                                bar = mm(bar),
                                part = mm(2.0 * radius)
                            ));
                        }
                        bar / 2.0
                    }
                    None => radius + length(side)?,
                };
                let stock_back = match &lathe.stock_length {
                    Some(v) => {
                        let bar = length(v)?;
                        if stock_face - bar > back + 1e-9 {
                            return Err(format!(
                                "The bar ({bar} mm) is shorter than the part and the stock in front of its face ({needed} mm).",
                                bar = mm(bar),
                                needed = mm(stock_face - back)
                            ));
                        }
                        stock_face - bar
                    }
                    None => back - length(bottom)?,
                };
                (stock_radius, stock_face, stock_back)
            }
            Stock::Body { body, occurrence } => {
                let placed = self.cam_body_placed(&crate::cam::CamBody {
                    body: *body,
                    occurrence: occurrence.clone(),
                })?;
                let chains = self.turn_section(&[placed], &frame)?;
                let pts = chains.iter().flat_map(|c| c.contour.vertices.iter());
                let (mut r, mut zf, mut zb) = (0.0_f64, f64::NEG_INFINITY, f64::INFINITY);
                for p in pts {
                    r = r.max(p.x);
                    zf = zf.max(p.y);
                    zb = zb.min(p.y);
                }
                if !zf.is_finite() {
                    return Err(
                        "The stock body does not reach the spindle axis's plane.".to_owned()
                    );
                }
                (r, zf.max(face), zb)
            }
        };
        // The work zero along the axis: the place the setup's origin names
        // gets the Z of Origin Z (0 when left out), so everything moves by
        // the place's Z less that.
        let place = match &setup.wcs.origin {
            WcsOrigin::PartFront => face,
            WcsOrigin::StockFront => stock_face,
            WcsOrigin::PartBack => back,
            WcsOrigin::Stock { .. } | WcsOrigin::Model { .. } | WcsOrigin::Point { .. } => 0.0,
        };
        let origin_z = match &lathe.origin_z {
            Some(v) => length(v)?,
            None => 0.0,
        };
        let shift = place - origin_z;
        for v in outside.iter_mut().chain(inside.iter_mut()) {
            v.z -= shift;
        }
        let frame = WorkFrame {
            origin: frame.to_model([0.0, 0.0, shift]),
            ..frame
        };
        let (stock_face, stock_back) = (stock_face - shift, stock_back - shift);
        let bore = match &lathe.stock_bore {
            Some(v) => length(v)? / 2.0,
            None => 0.0,
        };
        let part = TurnPart {
            outside,
            inside,
            stock_radius,
            stock_inner_radius: bore,
            stock_face,
        };
        part.validate()?;
        let change = self.turn_change(&lathe, stock_radius, stock_face)?;
        Ok(TurnFrame {
            frame,
            part,
            stock_back,
            change,
            bar_only: false,
        })
    }

    fn turn_change(
        &self,
        lathe: &crate::cam::LatheSetup,
        stock_radius: f64,
        stock_face: f64,
    ) -> Result<[f64; 2], String> {
        Ok([
            match self.cam_value(&lathe.change_diameter, ValueKind::Length)? {
                Some(d) => d / 2.0,
                None => stock_radius + 50.0,
            },
            self.cam_value(&lathe.change_z, ValueKind::Length)?
                .unwrap_or(stock_face + 50.0),
        ])
    }

    fn turn_frame_bar_only(
        &self,
        setup: &CamSetup,
        axes: WorkFrame,
        axis_point: Option<[f64; 3]>,
    ) -> Result<TurnFrame, String> {
        let params = self.parameters();
        let length = |v: &CamValue| v.evaluate(params, ValueKind::Length);
        let lathe = setup.lathe.clone().unwrap_or_default();
        let zero = match &setup.wcs.origin {
            WcsOrigin::Point { at, occurrence } => Some(self.cam_point(at, occurrence)?),
            // The part's front is where a stock point puts the zero; the
            // stock's front and the part's back move it along the axis
            // once the bar is known (below, mitcad#2761).
            WcsOrigin::Stock { .. }
            | WcsOrigin::Model { .. }
            | WcsOrigin::PartFront
            | WcsOrigin::StockFront
            | WcsOrigin::PartBack => None,
        };
        // The axis through its own point, else through the work zero,
        // else through the design's origin.
        let on_axis = axes.to_work(axis_point.or(zero).unwrap_or([0.0; 3]));
        let zero_z = match zero {
            Some(p) => axes.to_work(p)[2],
            None => on_axis[2],
        };
        let frame = WorkFrame {
            origin: axes.to_model([on_axis[0], on_axis[1], zero_z]),
            ..axes
        };
        let (stock_radius, stock_face, stock_back) = match &setup.stock {
            Stock::Fixed { .. } => return Err(FIXED_ON_LATHE.to_owned()),
            Stock::Round { .. } => return Err(ROUND_ON_LATHE.to_owned()),
            Stock::AroundBodies { top, .. } => {
                let (Some(diameter), Some(bar)) = (&lathe.stock_diameter, &lathe.stock_length)
                else {
                    return Err(
                        "The setup has no bodies to turn: give the bar's diameter and length to turn points profiles without a model."
                            .to_owned(),
                    );
                };
                let face = length(top)?;
                (length(diameter)? / 2.0, face, face - length(bar)?)
            }
            Stock::Body { body, occurrence } => {
                let placed = self.cam_body_placed(&crate::cam::CamBody {
                    body: *body,
                    occurrence: occurrence.clone(),
                })?;
                let chains = self.turn_section(&[placed], &frame)?;
                let pts = chains.iter().flat_map(|c| c.contour.vertices.iter());
                let (mut r, mut zf, mut zb) = (0.0_f64, f64::NEG_INFINITY, f64::INFINITY);
                for p in pts {
                    r = r.max(p.x);
                    zf = zf.max(p.y);
                    zb = zb.min(p.y);
                }
                if !zf.is_finite() {
                    return Err(
                        "The stock body does not reach the spindle axis's plane.".to_owned()
                    );
                }
                (r, zf, zb)
            }
        };
        if !(stock_radius.is_finite() && stock_radius > 0.0) {
            return Err("The stock needs a diameter above zero.".to_owned());
        }
        // A work zero at the stock's front or at the part's back: the bar's
        // face or its back (the part being the bar from the zero towards
        // the chuck, a zero at its back leaves no part and is refused
        // below).
        let shift = match &setup.wcs.origin {
            WcsOrigin::StockFront => Some(stock_face),
            WcsOrigin::PartBack => Some(stock_back),
            _ => None,
        };
        let (frame, stock_face, stock_back) = match shift {
            None => (frame, stock_face, stock_back),
            Some(shift) => {
                let moved = WorkFrame {
                    origin: axes.to_model([on_axis[0], on_axis[1], zero_z + shift]),
                    ..axes
                };
                (moved, stock_face - shift, stock_back - shift)
            }
        };
        // The part's face at the work zero, or at the stock's face when
        // that is behind it.
        // What is wrong says what to change (mitcad#2816): the work zero,
        // the bar's length against its top margin, or the stock body's
        // place.
        let face = stock_face.min(0.0);
        if stock_back >= face - 1e-9 {
            return Err(match (&setup.wcs.origin, &setup.stock) {
                (WcsOrigin::PartBack, _) => {
                    "With the work zero at the back of the part, a setup without bodies has no part to turn: put the work zero at the front of the part or of the stock."
                }
                (_, Stock::Fixed { .. }) => FIXED_ON_LATHE,
                (_, Stock::Round { .. }) => ROUND_ON_LATHE,
                (_, Stock::AroundBodies { .. }) => {
                    "The bar must be longer than the stock in front of its face: make Bar Length longer than Top Margin."
                }
                (_, Stock::Body { .. }) => {
                    "The stock body does not reach from the work zero towards the chuck: put the work zero at the front of the stock or on the stock body."
                }
            }
            .to_owned());
        }
        let bore = match &lathe.stock_bore {
            Some(v) => length(v)? / 2.0,
            None => 0.0,
        };
        let (outside, inside) = if bore > 0.0 {
            (
                vec![
                    turn::PV::new(bore, face),
                    turn::PV::new(stock_radius, face),
                    turn::PV::new(stock_radius, stock_back),
                ],
                vec![turn::PV::new(bore, face), turn::PV::new(bore, stock_back)],
            )
        } else {
            (
                vec![
                    turn::PV::new(0.0, face),
                    turn::PV::new(stock_radius, face),
                    turn::PV::new(stock_radius, stock_back),
                ],
                Vec::new(),
            )
        };
        let part = TurnPart {
            outside,
            inside,
            stock_radius,
            stock_inner_radius: bore,
            stock_face,
        };
        part.validate()?;
        let change = self.turn_change(&lathe, stock_radius, stock_face)?;
        Ok(TurnFrame {
            frame,
            part,
            stock_back,
            change,
            bar_only: true,
        })
    }

    fn turn_zero_point(
        &self,
        at: &GeomRef,
        occurrence: &OccurrencePath,
        z: [f64; 3],
    ) -> Result<[f64; 3], String> {
        if let Ok(point) = self.cam_point(at, occurrence) {
            return Ok(point);
        }
        let Ok(plane) = self.resolve_plane(at) else {
            return self.cam_point(at, occurrence);
        };
        let placement = self.cam_placement(self.cam_ref_owner(at), occurrence)?;
        let normal = placement.apply_vector(cross(plane.x_axis, plane.y_axis));
        let length = norm(normal);
        if length < 1e-12 || dot(normal, z).abs() < length * (1.0 - 1e-6) {
            return Err(
                "The face picked as the work zero must be flat across the spindle axis.".to_owned(),
            );
        }
        Ok(placement.apply_point(plane.origin))
    }

    fn turn_face_extent(
        &self,
        tf: &TurnFrame,
        input: &CamInput,
        smallest: bool,
    ) -> Result<([f64; 2], f64), String> {
        let CamInput::Face { body, face, .. } = input else {
            return Err("Pick the face the operation cuts.".to_owned());
        };
        let shape = self.body_shape(*body).ok_or_else(|| {
            "A body the operation reads is not in the design at the timeline marker.".to_owned()
        })?;
        let placement = self.cam_input_placement(input)?;
        let plane = local_plane(&tf.frame, &placement);
        let curves: Vec<crate::Curve3> = self
            .kernel()
            .section_curves(shape, Some(face), &plane)
            .map_err(|_| "The picked face cannot be cut through the spindle axis.".to_owned())?
            .into_iter()
            .map(|c| c.curve)
            .collect();
        let segs = half(Self::cam_curve_segments(
            &curves,
            &placement,
            &profile_frame(&tf.frame),
        ));
        if segs.is_empty() {
            return Err("The picked face is not on the turned profile.".to_owned());
        }
        let mut z = [f64::INFINITY, f64::NEG_INFINITY];
        let mut x = if smallest { f64::INFINITY } else { 0.0 };
        for s in &segs {
            for p in [s.a, s.b] {
                z[0] = z[0].min(p[1]);
                z[1] = z[1].max(p[1]);
                x = if smallest { x.min(p[0]) } else { x.max(p[0]) };
            }
        }
        Ok((z, x))
    }

    fn turn_limits(
        &self,
        op: &CamOperation,
        tool: &crate::cam::CamTool,
        plunge: f64,
    ) -> Result<TurnLimits, String> {
        use ValueKind::Length;
        let t = op.turning.clone().unwrap_or_default();
        let entry = if plunge > 0.0 {
            plunge
        } else {
            tool.back_angle()
                .map_or(0.0, |b| (b - crate::cam::PLUNGE_CLEARANCE).max(0.0))
        };
        Ok(TurnLimits {
            from: self.cam_value(&t.limit_from, Length)?,
            to: self.cam_value(&t.limit_to, Length)?,
            entry,
            x: self.turn_limit_x(op)?,
        })
    }

    fn turn_limit_x(&self, op: &CamOperation) -> Result<Option<f64>, String> {
        let t = op.turning.clone().unwrap_or_default();
        Ok(self
            .cam_value(&t.limit_x, ValueKind::Length)?
            .map(|d| d / 2.0))
    }

    fn turn_rough_op(
        &self,
        machine: &CamMachine,
        op: &CamOperation,
        side: TurnSide,
        plunge: crate::cam::Plunge,
    ) -> Result<(RoughOp, TurningTool, TurnLimits), String> {
        use ValueKind::Length;
        let tool = machine.tools.get(op.tool).ok_or_else(|| {
            "The operation's tool is not in the machine's tool library.".to_owned()
        })?;
        let engine_tool: TurningTool = tool.turning_engine()?;
        let t = op.turning.clone().unwrap_or_default();
        let allowance = self.cam_value(&op.stock_to_leave, Length)?.unwrap_or(0.2);
        let rough_op = RoughOp {
            side,
            depth: self
                .cam_value(&t.depth_of_cut, Length)?
                .unwrap_or_else(|| engine_tool.max_depth.min(2.0)),
            retract: self.cam_value(&op.heights.retract, Length)?.unwrap_or(0.5),
            allowance_x: allowance,
            allowance_z: self
                .cam_value(&t.stock_to_leave_z, Length)?
                .unwrap_or(allowance / 2.0),
            clearance: self
                .cam_value(&op.heights.clearance, Length)?
                .unwrap_or(2.0),
            feed: self.cam_value(&t.feed_per_rev, Length)?.unwrap_or(0.25),
            // Into undercuts as the Plunge choice and the tool allow.
            plunge: plunge.angle(tool)?,
        };
        let limits = self.turn_limits(op, tool, rough_op.plunge)?;
        Ok((rough_op, engine_tool, limits))
    }

    fn turn_drill_op(
        &self,
        tf: &TurnFrame,
        machine: &CamMachine,
        op: &CamOperation,
    ) -> Result<(DrillOp, TurningTool), String> {
        use ValueKind::Length;
        let OperationKind::TurnDrill {
            depth, tip, peck, ..
        } = &op.kind
        else {
            return Err("It is not a Turn Drill.".to_owned());
        };
        let tool = machine.tools.get(op.tool).ok_or_else(|| {
            "The operation's tool is not in the machine's tool library.".to_owned()
        })?;
        let engine_tool = tool.on_centre_engine()?;
        if matches!(engine_tool.kind, turn::TurningToolKind::Tap { .. }) {
            return Err("A tap only taps: choose Tapping as the Cycle.".to_owned());
        }
        let part = &tf.part;
        let face = part.face_z();
        let (z, tip) = match self.cam_value(depth, Length)? {
            Some(d) if d > 0.0 => (face - d, *tip),
            Some(_) => return Err("The hole's depth must be above zero.".to_owned()),
            None => turn::drill::bore_bottom(part).ok_or_else(|| {
                "The part has no bore to drill for: give the hole's depth.".to_owned()
            })?,
        };
        let t = op.turning.clone().unwrap_or_default();
        let deep = part.stock_face.max(face) - z;
        let step = self.cam_value(&t.peck, Length)?.unwrap_or(tool.diameter);
        let feed = self
            .cam_value(&t.feed_per_rev, Length)?
            .unwrap_or_else(|| turn_drill_feed(tool));
        let drill = DrillOp {
            z,
            tip,
            peck: match peck.unwrap_or_else(|| TurnPeck::auto(tool, deep)) {
                TurnPeck::None => turn::Pecking::None,
                TurnPeck::ChipBreak => turn::Pecking::ChipBreak { depth: step },
                TurnPeck::FullRetract => turn::Pecking::FullRetract { depth: step },
            },
            clearance: self
                .cam_value(&op.heights.clearance, Length)?
                .unwrap_or(2.0),
            feed,
        };
        holder_clear(
            part,
            tool,
            drill.tip_z(&engine_tool).map_err(|e| e.message)?,
        )?;
        Ok((drill, engine_tool))
    }

    fn turn_drill_warnings(&self, setup: &CamSetup, run: &TurnRun<'_>) -> Vec<(u32, String)> {
        let Ok(tf) = &run.frame else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for computed in &run.operations {
            let Some(Ok(made)) = &computed.result else {
                continue;
            };
            let turn::TurningToolKind::Drill { diameter, .. } = made.tool.kind else {
                continue;
            };
            if made.direction == engine::SpindleDirection::Ccw {
                out.push((
                    computed.id,
                    "The spindle turns counterclockwise: only a left-hand tool cuts that way. Choose Clockwise for a right-hand one."
                        .to_owned(),
                ));
            }
            let back = if made.sub {
                self.turn_sub_frame(setup, tf).ok().map(|s| s.stock_back)
            } else {
                Some(tf.stock_back)
            };
            let deepest = made.path.bounds().map(|(low, _)| low[1]);
            if let (Some(back), Some(z)) = (back, deepest)
                && z < back - 1e-6
            {
                let mm = |v: f64| engine::post::number(v, 2);
                out.push((
                    computed.id,
                    format!(
                        "The drill comes out {} mm behind the stock, inside the chuck: check that no part stop is there and that the chuck's bore is wider than {} mm.",
                        mm(back - z),
                        mm(diameter)
                    ),
                ));
            }
        }
        out
    }

    fn turn_tap_op(
        &self,
        tf: &TurnFrame,
        op: &CamOperation,
        tool: &CamTool,
    ) -> Result<turn::TapOp, String> {
        use ValueKind::Length;
        let OperationKind::TurnDrill { depth, .. } = &op.kind else {
            return Err("It is not a Turn Drill.".to_owned());
        };
        if op.sub_spindle {
            return Err("A tap taps on the main spindle only.".to_owned());
        }
        let part = &tf.part;
        let z = match self.cam_value(depth, Length)? {
            Some(d) if d > 0.0 => part.face_z() - d,
            Some(_) => return Err("The hole's depth must be above zero.".to_owned()),
            None => match turn::drill::bore_bottom(part) {
                Some((z, false)) => z,
                Some((_, true)) => {
                    return Err(
                        "The part's bore is a blind one: give the depth the tap goes to."
                            .to_owned(),
                    );
                }
                None => {
                    return Err("The part has no bore to tap: give the thread's depth.".to_owned());
                }
            },
        };
        holder_clear(part, tool, z)?;
        Ok(turn::TapOp {
            z,
            clearance: self
                .cam_value(&op.heights.clearance, Length)?
                .unwrap_or(2.0),
        })
    }

    fn turn_tap_warning(
        &self,
        tf: &TurnFrame,
        machine: &CamMachine,
        setup: &CamSetup,
        op: &CamOperation,
        drill: f64,
    ) -> Option<String> {
        let tool = machine.tools.get(op.tool)?;
        let wants = 0.5 * drill;
        let z = self.turn_tap_op(tf, op, tool).ok()?.z;
        // What a drill a little under the tap drill leaves will do.
        let wide = |radius: f64| radius >= 0.97 * wants;
        if wide(tf.part.stock_inner_radius) {
            return None;
        }
        let before: Vec<&CamOperation> = setup
            .operations
            .iter()
            .take_while(|o| o.id != op.id)
            .filter(|o| !o.suppressed && !o.sub_spindle)
            .collect();
        if before.iter().any(|o| {
            matches!(
                &o.kind,
                OperationKind::TurnRough { side, .. } | OperationKind::TurnFinish { side, .. }
                    if *side == TurnSide::Inside
            )
        }) {
            return None;
        }
        let holes: Vec<DrilledHole> = before
            .iter()
            .filter_map(|o| self.turn_drill_op(tf, machine, o).ok())
            .filter_map(|(d, drill)| d.hole(&tf.part, &drill).ok().flatten())
            .collect();
        let mm = |v: f64| engine::post::number(v, 2);
        let name = &op.name;
        let widest = holes.iter().map(|h| h.radius).reduce(f64::max);
        let deepest = holes
            .iter()
            .filter(|h| wide(h.radius))
            .map(|h| h.z)
            .reduce(f64::min);
        match (widest, deepest) {
            (None, _) => Some(format!(
                "{name}: no drilling on center before it. A tap needs its hole drilled first."
            )),
            (Some(r), None) => Some(format!(
                "{name}: the hole drilled before it is {} mm wide, narrower than the tap's drill ({} mm).",
                mm(2.0 * r),
                mm(2.0 * wants)
            )),
            // (The heights with their unit for the person, as before for
            // agents and the log, mitcad#6648.)
            (_, Some(bottom)) if bottom > z + 1e-6 => {
                let (ends, goes) = (mm(bottom), mm(z));
                Some(crate::notice::said(
                    format!(
                        "{name}: the hole drilled before it ends at Z {ends} mm, the tap goes to Z {goes} mm."
                    ),
                    format!(
                        "{name}: the hole drilled before it ends at Z {ends}, the tap goes to Z {goes}."
                    ),
                ))
            }
            _ => None,
        }
    }

    fn turn_bore_warnings(&self, run: &TurnRun<'_>) -> Vec<(u32, String)> {
        let Ok(tf) = &run.frame else {
            return Vec::new();
        };
        let made: Vec<(&TurnComputed, TurningProgramOp)> = run
            .operations
            .iter()
            .filter_map(|c| match &c.result {
                Some(Ok(op)) => Some((c, op.clone())),
                _ => None,
            })
            .collect();
        let tool_of = |op: &TurningProgramOp| run.machine.tools.get(op.tool.number);
        if !made
            .iter()
            .any(|(_, op)| tool_of(op).is_some_and(|t| t.shape.cuts_in_bore()))
        {
            return Vec::new();
        }
        let (computed, ops): (Vec<_>, Vec<_>) = made.into_iter().unzip();
        let mm = |v: f64| engine::post::number(v, 2);
        // Measured on the stock's grid: a bore finished to 16 is 15.96.
        let measured = |v: f64| engine::post::number(v, 1);
        turn::bores_entered(&tf.part, &ops)
            .into_iter()
            .zip(computed.iter().zip(&ops))
            .filter_map(|(bore, (c, op))| {
                let (bore, tool) = (2.0 * bore?, tool_of(op)?);
                // The bore is known to a little less than this.
                let narrow = |needs: f64| bore < needs - 0.05;
                let name = &c.name;
                let message = match tool.min_bore {
                    Some(needs) if narrow(needs) => format!(
                        "{name}: its tool needs a bore of at least {} mm, and goes into one of {} mm.",
                        mm(needs),
                        measured(bore)
                    ),
                    // (A smallest bore under the bar's own size helps nobody.)
                    _ if narrow(tool.diameter) => format!(
                        "{name}: its bar is {} mm thick, and goes into a bore of {} mm.",
                        mm(tool.diameter),
                        measured(bore)
                    ),
                    _ => return None,
                };
                Some((c.id, message))
            })
            .collect()
    }

    fn turn_hole_warnings(&self, setup: &CamSetup, run: &TurnRun<'_>) -> Vec<(u32, String)> {
        let mut found = self.turn_tap_warnings(setup, run);
        found.extend(self.turn_bore_warnings(run));
        let place = |id: u32| run.operations.iter().position(|c| c.id == id);
        found.sort_by_key(|(id, _)| place(*id));
        found
    }

    fn turn_tap_warnings(&self, setup: &CamSetup, run: &TurnRun<'_>) -> Vec<(u32, String)> {
        let Ok(tf) = &run.frame else {
            return Vec::new();
        };
        run.operations
            .iter()
            .filter_map(|c| {
                let Some(Ok(made)) = &c.result else {
                    return None;
                };
                let turn::TurningToolKind::Tap { drill, .. } = made.tool.kind else {
                    return None;
                };
                let op = setup.operation(c.id)?;
                let words = self.turn_tap_warning(tf, run.machine, setup, op, drill)?;
                Some((c.id, words))
            })
            .collect()
    }

    fn turn_tap_in_hole(
        &self,
        setup: &CamSetup,
        tf: &TurnFrame,
        machine: &CamMachine,
        op: &CamOperation,
        mut made: TurningProgramOp,
    ) -> TurningProgramOp {
        if let turn::TurningToolKind::Tap { drill, .. } = &mut made.tool.kind
            && let Some(tool) = machine.tools.get(op.tool)
            && let Ok(tapping) = self.turn_tap_op(tf, op, tool)
            && let Some(wanted) = self
                .cam_tap_on_axis(setup, &tf.frame, tool, tapping.z)
                .and_then(|tap| tap.tap_drill_diameter())
        {
            *drill = wanted;
        }
        made
    }

    fn turn_tap_runs_on(setup: &CamSetup, run: &TurnRun<'_>) -> Vec<(u32, String)> {
        let Ok(tf) = &run.frame else {
            return Vec::new();
        };
        let dialect = setup
            .dialect
            .as_deref()
            .unwrap_or(&run.machine.machine.controller);
        if !engine::turning_dialect(dialect).is_some_and(|d| d.taps()) {
            return Vec::new();
        }
        run.operations
            .iter()
            .filter(|c| {
                matches!(&c.result, Some(Ok(o)) if taps(&o.tool)
                    && o.path.bounds().is_some_and(|(low, _)| low[1] > tf.stock_back + 1e-6))
            })
            .map(|c| (c.id, super::RIGID_TAP_RUNS_ON.to_owned()))
            .collect()
    }

    fn turn_in_drilled(
        &self,
        tf: &TurnFrame,
        machine: &CamMachine,
        op: &CamOperation,
        earlier: &[&CamOperation],
        cut: impl Fn(&TurnFrame) -> Result<TurnPath, String>,
    ) -> Result<TurnFrame, String> {
        let holes: Vec<DrilledHole> = earlier
            .iter()
            .filter(|o| o.sub_spindle == op.sub_spindle)
            .filter(|o| matches!(o.kind, OperationKind::TurnDrill { .. }))
            .filter_map(|o| self.turn_drill_op(tf, machine, o).ok())
            .filter_map(|(d, tool)| d.hole(&tf.part, &tool).ok().flatten())
            .collect();
        if holes.is_empty() {
            return Ok(tf.clone());
        }
        let with = |part: &TurnPart| TurnFrame {
            part: part.clone(),
            ..tf.clone()
        };
        turn::in_drilled(&tf.part, &holes, |part| {
            cut(&with(part)).map_err(engine::CamError::new)
        })
        .map(|part| with(&part))
        .map_err(|e| super::placed_refusal(e, None))
    }

    fn turn_compute_operation(
        &self,
        tf: &TurnFrame,
        machine: &CamMachine,
        op: &CamOperation,
        earlier: &[&CamOperation],
        profiles: &[PointsProfile],
    ) -> Result<TurningProgramOp, String> {
        use ValueKind::{Length, Number};
        let tool = machine.tools.get(op.tool).ok_or_else(|| {
            "The operation's tool is not in the machine's tool library.".to_owned()
        })?;
        let drilling = matches!(op.kind, OperationKind::TurnDrill { .. });
        let engine_tool: TurningTool = if drilling {
            tool.on_centre_engine()?
        } else {
            tool.turning_engine()?
        };
        let t = op.turning.clone().unwrap_or_default();
        let part = &tf.part;
        let clearance = self
            .cam_value(&op.heights.clearance, Length)?
            .unwrap_or(2.0);
        let feed_default = match op.kind {
            OperationKind::TurnFace => 0.2,
            OperationKind::TurnRough { .. } => 0.25,
            OperationKind::TurnFinish { .. } => 0.1,
            _ => 0.05,
        };
        let feed = self
            .cam_value(&t.feed_per_rev, Length)?
            .unwrap_or(feed_default);
        let depth = self
            .cam_value(&t.depth_of_cut, Length)?
            .unwrap_or_else(|| engine_tool.max_depth.min(2.0));
        let peck = self.cam_value(&t.peck, Length)?.unwrap_or(0.0);
        let max_rpm = self
            .cam_value(&t.max_rpm, Number)?
            .unwrap_or(machine.machine.spindle.max_rpm);
        let speed_default = match op.kind {
            OperationKind::TurnRough {
                side: TurnSide::Inside,
                ..
            }
            | OperationKind::TurnFinish {
                side: TurnSide::Inside,
                ..
            } => 150.0,
            OperationKind::TurnGroove { .. } | OperationKind::TurnThread { .. } => 100.0,
            OperationKind::TurnPartOff { .. } => 80.0,
            OperationKind::TurnDrill { .. } => turn_drill_speed(tool),
            _ => 200.0,
        };
        let surface_speed = self
            .cam_value(&t.surface_speed, Number)?
            .unwrap_or(speed_default);
        let rpm_given = self.cam_value(&op.cutting.spindle_rpm, Number)?;
        let rpm_at = |radius: f64| {
            rpm_given.unwrap_or_else(|| {
                (surface_speed * 1000.0 / (PI * (2.0 * radius).max(1.0)))
                    .min(max_rpm)
                    .round()
            })
        };
        let css = TurnSpindle::Css {
            surface_speed,
            max_rpm,
        };
        let constant = |radius: f64| TurnSpindle::Rpm {
            rpm: rpm_at(radius),
        };
        let spindle_for = |radius: f64| {
            if t.constant_rpm {
                constant(radius)
            } else {
                css
            }
        };
        let (path, spindle): (Result<TurnPath, engine::CamError>, TurnSpindle) = match &op.kind {
            OperationKind::TurnFace => (
                // Stopped at its X limit, short of the centre (GitHub
                // mitcad/Mitcad#834).
                turn::face_within(
                    part,
                    &FaceOp {
                        step: depth,
                        clearance,
                        feed,
                    },
                    &engine_tool,
                    &TurnLimits {
                        x: self.turn_limit_x(op)?,
                        ..TurnLimits::default()
                    },
                ),
                spindle_for(part.stock_radius),
            ),
            OperationKind::TurnRough { side, plunge } => {
                // Into undercuts too (mitcad#2549): written as moves then.
                // Within its limits along Z (mitcad#2629). The model's
                // contour or a points profile (mitcad#2766).
                let (rough_op, _, limits) = self.turn_rough_op(machine, op, *side, *plunge)?;
                let rough = |tf: &TurnFrame| {
                    let (part, start) = self.turn_profiled_part(tf, *side, t.profile, profiles)?;
                    let limits = Self::turn_from_start(limits, start);
                    turn::rough_within(&part, &rough_op, &engine_tool, &limits)
                        .map_err(|e| e.message)
                };
                let path = if *side == TurnSide::Inside {
                    rough(&self.turn_in_drilled(tf, machine, op, earlier, rough)?)
                } else {
                    rough(tf)
                };
                (
                    path.map_err(engine::CamError::new),
                    spindle_for(part.stock_radius),
                )
            }
            OperationKind::TurnFinish { side, plunge } => {
                let mut finish_op = FinishOp {
                    side: *side,
                    clearance,
                    feed,
                    // Into undercuts as the Plunge choice and the tool
                    // allow (mitcad#2503).
                    plunge: plunge.angle(tool)?,
                    roughed: false,
                };
                // A bore's from the hole the Turn Drills before it left.
                let from;
                let tf = if *side == TurnSide::Inside {
                    let bore = FinishOp {
                        roughed: true,
                        ..finish_op.clone()
                    };
                    let limits = self.turn_limits(op, tool, finish_op.plunge)?;
                    from = self.turn_in_drilled(tf, machine, op, earlier, |tf| {
                        let (part, start) =
                            self.turn_profiled_part(tf, *side, t.profile, profiles)?;
                        let limits = Self::turn_from_start(limits, start);
                        turn::finish_within(&part, &bore, &engine_tool, &limits)
                            .map_err(|e| e.message)
                    })?;
                    &from
                } else {
                    tf
                };
                // The model's contour or a points profile (mitcad#2766).
                let (part, start) = self.turn_profiled_part(tf, *side, t.profile, profiles)?;
                let part = &part;
                // Within its limits along Z (mitcad#2629), a profile's
                // start behind the face among them.
                let limits =
                    Self::turn_from_start(self.turn_limits(op, tool, finish_op.plunge)?, start);
                // The roughings of the side before it on its spindle
                // (mitcad#2549): what they leave in an undercut deeper
                // than the insert cuts is what the finish takes. One that
                // cannot be computed leaves nothing known, and so does
                // one following other geometry (the model or another
                // points profile, mitcad#2766); one following the same
                // profile counts within its own limits, the profile's
                // start among them.
                let roughings: Vec<(RoughOp, TurningTool, TurnLimits)> = earlier
                    .iter()
                    .filter(|o| !o.suppressed && o.sub_spindle == op.sub_spindle)
                    .filter(|o| o.turning.as_ref().and_then(|ot| ot.profile) == t.profile)
                    .filter_map(|o| match &o.kind {
                        OperationKind::TurnRough { side: s, plunge: p } if s == side => self
                            .turn_rough_op(machine, o, *s, *p)
                            .ok()
                            .map(|(r, tool, l)| (r, tool, Self::turn_from_start(l, start))),
                        _ => None,
                    })
                    .collect();
                // An undercut deeper than the insert cuts, or than it
                // cuts after the roughings: the depths in words, the
                // deepest point as the place, its Z in the detail.
                if let Some(deep) = turn::ops::too_deep_after_within(
                    part,
                    &finish_op,
                    &engine_tool,
                    &limits,
                    &roughings,
                )
                .map_err(|e| e.message)?
                {
                    return Err(too_deep_refusal(&tf.frame, &deep));
                }
                // Checked with the roughings: the engine need not refuse.
                finish_op.roughed = true;
                (
                    turn::finish_within(part, &finish_op, &engine_tool, &limits),
                    spindle_for(part.stock_radius),
                )
            }
            OperationKind::TurnGroove { side, z_from, z_to } => {
                let (from, to) = match (
                    self.cam_value(z_from, Length)?,
                    self.cam_value(z_to, Length)?,
                ) {
                    (Some(a), Some(b)) => (a, b),
                    _ => {
                        let input = op.inputs.first().ok_or_else(|| {
                            "Pick the groove's bottom face, or give the groove's Z from and to."
                                .to_owned()
                        })?;
                        let (z, _) = self.turn_face_extent(tf, input, false)?;
                        (z[1], z[0])
                    }
                };
                (
                    turn::groove(
                        part,
                        &GrooveOp {
                            side: *side,
                            z_from: from,
                            z_to: to,
                            peck,
                            clearance,
                            feed,
                        },
                        &engine_tool,
                    ),
                    spindle_for(part.stock_radius),
                )
            }
            OperationKind::TurnDrill { .. } if taps(&engine_tool) => (
                turn::tap(part, &self.turn_tap_op(tf, op, tool)?, &engine_tool),
                constant(0.5 * tool.diameter),
            ),
            OperationKind::TurnDrill { .. } => {
                let (drill, _) = self.turn_drill_op(tf, machine, op)?;
                (
                    turn::drill::drill(part, &drill, &engine_tool),
                    // On the axis a constant surface speed has no meaning.
                    constant(0.5 * tool.diameter),
                )
            }
            OperationKind::TurnPartOff { z } => (
                turn::part_off(
                    part,
                    &PartOp {
                        z: self.cam_value(z, Length)?,
                        to_x: 0.0,
                        peck,
                        clearance,
                        feed,
                    },
                    &engine_tool,
                ),
                spindle_for(part.stock_radius),
            ),
            OperationKind::TurnThread {
                side,
                pitch,
                diameter,
                diameter_end,
                z_start,
                z_end,
                depth: thread_depth,
                thread,
                tip_radius: op_tip,
                tip_corrected,
            } => {
                use crate::cam::threading::{ThreadCut, auto_depth, effective_tip};
                let pitch = pitch.evaluate(self.parameters(), Length)?;
                let inside = *side == TurnSide::Inside;
                // The standard thread the values were filled from
                // (mitcad#2782): its form sets the depth left out, its
                // taper an X2 left out; a size the table does not have,
                // or a multi-start one, is refused in words.
                let cut = thread
                    .as_ref()
                    .map(|t| ThreadCut::lookup(t.standard, &t.designation, inside, None))
                    .transpose()?;
                let given = (
                    self.cam_value(diameter, Length)?,
                    self.cam_value(z_start, Length)?,
                    self.cam_value(z_end, Length)?,
                );
                let standard_length = cut.as_ref().and_then(|c| c.length);
                let (crest, start, end) = match (given, standard_length) {
                    ((Some(d), Some(a), Some(b)), _) => (d / 2.0, a, b),
                    // A taper pipe thread with no end and no face: its
                    // standard length from its start.
                    ((Some(d), Some(a), None), Some(length)) if op.inputs.is_empty() => {
                        (d / 2.0, a, a - length)
                    }
                    _ => {
                        let input = op.inputs.first().ok_or_else(|| {
                            "Pick the threaded face, or give the thread's diameter, start and end."
                                .to_owned()
                        })?;
                        let (z, x) = self.turn_face_extent(tf, input, inside)?;
                        (
                            given.0.map_or(x, |d| d / 2.0),
                            given.1.unwrap_or(z[1]),
                            given.2.unwrap_or(z[0]),
                        )
                    }
                };
                // X2: as given, a taper when it is not X1; left out, a
                // taper pipe thread's 1:16 from the X1 in use over the Z
                // span in use, else straight.
                let crest_end = match self.cam_value(diameter_end, Length)? {
                    Some(d) => Some(d / 2.0),
                    None => cut
                        .as_ref()
                        .filter(|c| c.taper > 0.0)
                        .map(|c| c.end_diameter(2.0 * crest, start - end, inside) / 2.0),
                };
                // The insert's tip radius typed on the operation (Insert Tip
                // Radius, mitcad#3641), in place of the tool's; refused below
                // zero even when the depth is given.
                let op_tip = match self.cam_value(op_tip, Length)? {
                    Some(r) if !(r.is_finite() && r >= 0.0) => {
                        return Err("The Insert Tip Radius must be zero or more.".to_owned());
                    }
                    r => r,
                };
                // The depth: given, else the standard thread's form at this
                // pitch with a partial-profile insert's tip correction;
                // without a standard, from the pitch, corrected for a
                // partial-profile insert's tip on an operation that takes it
                // up (`effective_tip`; `cam_thread_standard` works it out the
                // same way for the panel).
                let height = match self.cam_value(thread_depth, Length)? {
                    Some(h) => h,
                    None => {
                        let crate::cam::ToolKind::Threading {
                            angle, tip_radius, ..
                        } = tool.shape
                        else {
                            return Err("Threading needs a threading tool.".to_owned());
                        };
                        auto_depth(
                            cut.as_ref().map(|c| c.form),
                            pitch,
                            inside,
                            angle,
                            effective_tip(
                                op_tip,
                                tip_radius,
                                cut.is_some(),
                                *tip_corrected == Some(true),
                            ),
                        )?
                    }
                };
                let first = self
                    .cam_value(&t.depth_of_cut, Length)?
                    .unwrap_or((height / 3.0).max(0.05));
                (
                    turn::thread(
                        &ThreadOp {
                            side: *side,
                            crest,
                            z_start: start,
                            z_end: end,
                            lead: pitch,
                            height,
                            first_depth: first,
                            min_depth: (height / 10.0).min(0.05),
                            finish_allowance: (height / 20.0).min(0.05),
                            spring_passes: 1,
                            run_in: 3.0,
                            clearance,
                            crest_end,
                        },
                        &engine_tool,
                    ),
                    // Threading runs at a constant speed.
                    constant(crest),
                )
            }
            _ => {
                return Err("A lathe setup takes turning operations only.".to_owned());
            }
        };
        // A tap turns the way its hand cuts, whatever the operation says.
        let direction = match engine_tool.kind {
            turn::TurningToolKind::Tap {
                left_hand: true, ..
            } => SpindleDirection::Ccw,
            turn::TurningToolKind::Tap { .. } => SpindleDirection::Cw,
            _ => op.spindle,
        };
        Ok(TurningProgramOp {
            name: op.name.clone(),
            tool: engine_tool,
            spindle,
            direction,
            coolant: op.coolant,
            path: path.map_err(|e| e.message)?,
            live: None,
            sub: false,
        })
    }

    fn compute_turning(
        &self,
        index: usize,
        only: Option<&[u32]>,
    ) -> Result<TurnRun<'_>, ModelError> {
        let setup = &self.state().cam.setups[index];
        let machine = setup
            .machine
            .as_deref()
            .and_then(|m| self.state().cam.machine(m))
            .ok_or_else(|| invalid(NO_MACHINE))?;
        let frame = self.turn_frame(setup);
        let sf = self.cam_setup_frame(setup);
        // The part turned round on the sub-spindle (mitcad#2319).
        let sub_frame = match &frame {
            Ok(tf) if setup.operations.iter().any(|o| o.sub_spindle) => {
                Some(self.turn_sub_frame(setup, tf))
            }
            _ => None,
        };
        let hand_over = match (
            &frame,
            setup.lathe.as_ref().and_then(|l| l.hand_over.as_ref()),
        ) {
            (Ok(tf), Some(h)) => Some(self.turn_hand_over(tf, h)),
            _ => None,
        };
        // The main spindle's operations after the sub-spindle's are refused
        // here, at Generate, not only when the program is written
        // (mitcad#2392).
        let misplaced = main_after_sub(setup);
        // The setup's points profiles (mitcad#2766).
        let profiles = setup
            .lathe
            .as_ref()
            .map_or(&[][..], |l| l.profiles.as_slice());
        let operations = setup
            .operations
            .iter()
            .filter(|op| only.is_none_or(|ids| ids.contains(&op.id)))
            .map(|op| {
                let fingerprint = self.cam_fingerprint(setup, &sf, Some(machine), op);
                // The operations before it that run, for a finish after a
                // roughing (mitcad#2549).
                let at = setup
                    .operations
                    .iter()
                    .position(|o| o.id == op.id)
                    .unwrap_or(0);
                let earlier: Vec<&CamOperation> = setup.operations[..at]
                    .iter()
                    .filter(|o| !o.suppressed && !misplaced.contains(&o.id))
                    .collect();
                let result = (!op.suppressed).then(|| match (&frame, &sub_frame) {
                    _ if misplaced.contains(&op.id) => Err(MAIN_AFTER_SUB.to_owned()),
                    (Err(e), _) => Err(e.clone()),
                    (Ok(_), Some(sub)) if op.sub_spindle => {
                        let sub = sub.as_ref().map_err(Clone::clone)?;
                        // Turning, or a live tool on the sub-spindle's C
                        // axis (mitcad#2375), in its work coordinates.
                        let mut turned = if op.kind.is_turning() {
                            self.turn_compute_operation(sub, machine, op, &earlier, profiles)?
                        } else {
                            self.live_compute_operation(setup, sub, machine, op)?
                        };
                        turned.sub = true;
                        Ok(turned)
                    }
                    (Ok(tf), _) if op.kind.is_turning() => self
                        .turn_compute_operation(tf, machine, op, &earlier, profiles)
                        .map(|made| self.turn_tap_in_hole(setup, tf, machine, op, made)),
                    // A live tool on the C axis (mitcad#2067).
                    (Ok(tf), _) => self.live_compute_operation(setup, tf, machine, op),
                });
                TurnComputed {
                    id: op.id,
                    name: op.name.clone(),
                    fingerprint,
                    result,
                }
            })
            .collect();
        // (A live tool's planning stopped by Cancel.)
        if self.monitor().is_some_and(|m| m.is_cancelled()) {
            return Err(ModelError::Cancelled);
        }
        Ok(TurnRun {
            frame,
            machine,
            operations,
            hand_over,
        })
    }

    fn turn_sub_frame(&self, setup: &CamSetup, tf: &TurnFrame) -> Result<TurnFrame, String> {
        // The bar alone (mitcad#2766) has no part to take over.
        if tf.bar_only {
            return Err(
                "The sub-spindle takes a part over only in a setup with bodies to turn.".to_owned(),
            );
        }
        let back = tf.part.back_z();
        let frame = WorkFrame {
            origin: tf.frame.to_model([0.0, 0.0, back]),
            x: tf.frame.x,
            y: scale(tf.frame.y, -1.0),
            z: scale(tf.frame.z, -1.0),
        };
        let bodies = self.cam_setup_bodies(setup)?;
        let chains = self.turn_section(&bodies, &frame)?;
        let widest =
            |c: &outline::Chain| c.contour.vertices.iter().map(|v| v.x).fold(0.0, f64::max);
        let chain = chains
            .iter()
            .max_by(|a, b| widest(a).total_cmp(&widest(b)))
            .ok_or_else(|| "The part's back cannot be cut through the spindle axis.".to_owned())?;
        let (outside, inside) = split_profile(&chain.contour)?;
        let (outside, inside) = self.turn_spun(setup, &bodies, &frame, outside, inside)?;
        let live = |o: &&CamOperation| !o.suppressed;
        let first = setup
            .operations
            .iter()
            .position(|o| o.sub_spindle && !o.suppressed);
        let parting = first.and_then(|i| setup.operations[..i].iter().rev().find(live));
        let cut = match parting.map(|o| &o.kind) {
            Some(OperationKind::TurnPartOff { z }) => match z {
                Some(v) => v.evaluate(self.parameters(), ValueKind::Length)?,
                None => back,
            },
            _ => tf.stock_back,
        };
        let face = outside.first().map_or(0.0, |v| v.z);
        let part = TurnPart {
            outside,
            inside,
            stock_radius: tf.part.stock_radius,
            stock_inner_radius: tf.part.stock_inner_radius,
            stock_face: (back - cut).max(face),
        };
        part.validate()?;
        let clear = tf.change[1] - tf.part.stock_face;
        let change = [tf.change[0], part.stock_face + clear];
        Ok(TurnFrame {
            frame,
            part,
            stock_back: back - tf.part.stock_face,
            change,
            bar_only: false,
        })
    }

    fn turn_hand_over(
        &self,
        tf: &TurnFrame,
        h: &crate::cam::HandOverSetup,
    ) -> Result<turn::HandOver, String> {
        let params = self.parameters();
        let value = |v: &Option<CamValue>, kind: ValueKind, default: f64| match v {
            Some(v) => v.evaluate(params, kind),
            None => Ok(default),
        };
        let (face, back) = (tf.part.face_z(), tf.part.back_z());
        let hand_over = turn::HandOver {
            grip_z: value(
                &h.grip_z,
                ValueKind::Length,
                face - (0.5 * (face - back)).min(10.0),
            )?,
            withdraw: value(&h.withdraw, ValueKind::Length, 50.0)?,
            rpm: value(&h.rpm, ValueKind::Number, 500.0)?,
            feed: value(&h.feed, ValueKind::Length, 1000.0)?,
            work_offset: h.work_offset.unwrap_or(2),
            back_z: back,
        };
        hand_over.validate().map_err(|e| e.message)?;
        Ok(hand_over)
    }

    fn turn_program(setup: &CamSetup, run: &TurnRun<'_>) -> Result<TurningProgram, String> {
        let tf = run.frame.as_ref().map_err(Clone::clone)?;
        let mut program = TurningProgram::new(&setup.name, tf.change);
        program.work_offset = setup.work_offset;
        if let Some(number) = setup.lathe.as_ref().and_then(|l| l.program_number) {
            program.number = number;
        }
        // The lathe's codes of the C axis and its live tools (mitcad#2067).
        if let Some(lathe) = &run.machine.machine.lathe {
            program.mill_turn = lathe.mill_turn.clone();
            // The tool change position by the controller's G30, the
            // lathe's choice (mitcad#2765).
            program.change_g30 = lathe.change_g30;
        }
        // The sub-spindle's hand-over (mitcad#2319).
        if let Some(hand_over) = &run.hand_over {
            program.hand_over = Some(hand_over.clone()?);
        }
        // Where each operation's manual G-code goes (mitcad#2506): after
        // the operations written up to it, a suppressed one's where it
        // would be.
        let mut written_after: Vec<(u32, usize)> = Vec::new();
        for computed in &run.operations {
            match &computed.result {
                None => {}
                Some(Ok(op)) => program.operations.push(op.clone()),
                Some(Err(e)) => return Err(format!("{}: {e}", computed.name)),
            }
            written_after.push((computed.id, program.operations.len()));
        }
        if program.operations.is_empty() {
            return Err("The setup has no operations to write.".to_owned());
        }
        for block in setup.lathe.iter().flat_map(|l| &l.manual_code) {
            let at = match block.after {
                None => 0,
                Some(after) => match written_after.iter().find(|(id, _)| *id == after) {
                    Some(&(_, at)) => at,
                    // Some of the setup's operations posted (mitcad#2806):
                    // a block after one left out is left out with it.
                    None if setup.operations.iter().any(|o| o.id == after) => continue,
                    None => {
                        return Err(format!(
                            "The manual G-code {} follows an operation the setup does not have.",
                            block.name
                        ));
                    }
                },
            };
            program.manual.push(turn::ManualBlock {
                name: block.name.clone(),
                at,
                lines: block.lines(),
            });
        }
        // The program in the order the blocks are written: by place, and
        // in the setup's order at one place.
        program.manual.sort_by_key(|b| b.at);
        Ok(program)
    }

    fn turn_findings(
        &self,
        setup: &CamSetup,
        run: &TurnRun<'_>,
        program: &TurningProgram,
    ) -> Value {
        let mut findings = match self.turn_placement(setup, run) {
            Some(placement) => json!(turn::check_lathe(&run.machine.machine, program, &placement)),
            None => json!([]),
        };
        // The tappings and bars to look at (`hole`): not the machine's.
        if let Some(list) = findings.as_array_mut() {
            let made: Vec<u32> = run
                .operations
                .iter()
                .filter(|c| matches!(c.result, Some(Ok(_))))
                .map(|c| c.id)
                .collect();
            for (id, message) in self.turn_hole_warnings(setup, run) {
                let index = made.iter().position(|o| *o == id);
                list.push(json!({"message": message, "operation": index, "kind": "hole"}));
            }
        }
        findings
    }

    fn turn_placement(
        &self,
        setup: &CamSetup,
        run: &TurnRun<'_>,
    ) -> Option<turn::check::TurnPlacement> {
        let (Some(origin), Ok(tf)) = (setup.placement, &run.frame) else {
            return None;
        };
        let chuck_z = setup
            .lathe
            .as_ref()
            .and_then(|l| l.chuck_gap.as_ref())
            .and_then(|v| v.evaluate(self.parameters(), ValueKind::Length).ok())
            .map(|gap| tf.stock_back - gap);
        Some(turn::check::TurnPlacement {
            work_z: origin[2],
            chuck_z,
        })
    }

    fn turn_view_path(path: &TurnPath) -> Toolpath {
        Self::turn_view_moves(path).0
    }

    fn turn_view_moves(path: &TurnPath) -> (Toolpath, Vec<usize>) {
        let mut moves = Vec::new();
        let mut source = Vec::new();
        let mut at: Option<[f64; 2]> = None;
        for (index, m) in path.moves.iter().enumerate() {
            let pts = match at {
                Some(from) => turn::move_points(from, m, 0.005),
                None => vec![m.to()],
            };
            for p in pts {
                let to = [p[0], 0.0, p[1]];
                moves.push(match *m {
                    TurnMove::Rapid { .. } => Move::Rapid { to },
                    TurnMove::Line { feed, .. } | TurnMove::Arc { feed, .. } => {
                        Move::Line { to, feed }
                    }
                    TurnMove::Thread { lead: feed, .. } | TurnMove::Tap { pitch: feed, .. } => {
                        Move::Line { to, feed }
                    }
                });
                source.push(index);
            }
            at = Some(m.to());
        }
        (
            Toolpath {
                dwells: Vec::new(),
                moves,
                cycles: Vec::new(),
            },
            source,
        )
    }

    fn turn_readout_json(
        value: &mut Value,
        setup: &CamSetup,
        run: &TurnRun<'_>,
        sub: bool,
        work: Option<Toolpath>,
        source: Vec<usize>,
        moves: bool,
    ) {
        let hand_over = run.hand_over.as_ref().and_then(|h| h.as_ref().ok());
        let work_offset = match (hand_over, sub) {
            (Some(h), true) => h.work_offset,
            _ => setup.work_offset,
        };
        value["work_offset"] = json!(work_offset);
        if !moves {
            return;
        }
        value["source_moves"] = json!(source);
        if let Some(work) = work {
            value["work_toolpath"] = json!(work);
        }
    }

    fn turn_frame_json(frame: &Result<TurnFrame, String>) -> Value {
        match frame {
            Ok(tf) => {
                let r = tf.part.stock_radius;
                json!({
                    "origin": tf.frame.origin,
                    "x": tf.frame.x,
                    "y": tf.frame.y,
                    "z": tf.frame.z,
                    "stock_min": [-r, -r, tf.stock_back],
                    "stock_max": [r, r, tf.part.stock_face],
                    "bodies_top": tf.part.face_z(),
                    "safe_z": tf.change[1],
                    "turning": {
                        "part": tf.part,
                        "stock_back": tf.stock_back,
                        "change": tf.change,
                    },
                })
            }
            Err(e) => json!({"error": e}),
        }
    }

    fn generate_turning(&self, index: usize, cam: &mut CamState) -> Result<Value, ModelError> {
        let run = self.compute_turning(index, None)?;
        let setup = &self.state().cam.setups[index];
        let rapid = run.machine.machine.rapid_feed;
        // A work frame that is not found fails every operation: it is
        // reported as the setup's, not as theirs (mitcad#2841).
        let failures = self.side_cache::<CamFailures>();
        let setup_failed = run.frame.is_err();
        let mut operations = Vec::new();
        for computed in &run.operations {
            let mut entry = json!({"id": computed.id, "name": computed.name});
            let failure = match &computed.result {
                Some(Err(e)) if !setup_failed => Some((computed.fingerprint, e.clone())),
                _ => None,
            };
            failures.record(computed.id, failure);
            match &computed.result {
                None => entry["state"] = json!("suppressed"),
                Some(Ok(op)) => {
                    if let Some(target) = cam.setups[index]
                        .operations
                        .iter_mut()
                        .find(|o| o.id == computed.id)
                    {
                        target.generated = Some(hex(computed.fingerprint));
                    }
                    entry["state"] = json!("up_to_date");
                    if let Some(live) = &op.live {
                        // A live tool's moves, feeds per minute (mitcad#2067).
                        entry["cut_length"] = json!(live.path.cut_length());
                        entry["duration"] = json!(live.path.duration(rapid));
                        entry["moves"] = json!(live.path.moves.len());
                    } else {
                        entry["cut_length"] = json!(op.path.cut_length());
                        entry["duration"] =
                            json!(op.path.duration(rapid, |x| op.spindle.rpm_at(x)));
                        entry["moves"] = json!(op.path.moves.len());
                    }
                }
                Some(Err(e)) => {
                    entry["state"] = json!("failed");
                    entry["error"] = json!(e);
                }
            }
            operations.push(entry);
        }
        for (id, note) in self
            .turn_drill_warnings(setup, &run)
            .into_iter()
            .chain(Self::turn_tap_runs_on(setup, &run))
        {
            if let Some(entry) = operations.iter_mut().find(|o| o["id"] == json!(id)) {
                match entry["notes"].as_array_mut() {
                    Some(notes) => notes.push(json!(note)),
                    None => entry["notes"] = json!([note]),
                }
            }
        }
        let findings = match Self::turn_program(setup, &run) {
            Ok(program) => self.turn_findings(setup, &run, &program),
            Err(_) => json!([]),
        };
        let mut value = json!({
            "id": setup.id,
            "name": setup.name,
            "operations": operations,
            "findings": findings,
            "turning": true,
        });
        if let Err(e) = &run.frame {
            value["error"] = json!(e);
        }
        Ok(value)
    }

    fn turning_toolpaths_json(
        &self,
        index: usize,
        operations: Option<&[u32]>,
        moves: bool,
    ) -> Result<Value, ModelError> {
        let setup = &self.state().cam.setups[index];
        let run = self.compute_turning(index, operations)?;
        let rapid = run.machine.machine.rapid_feed;
        let ops: Vec<Value> = run
            .operations
            .iter()
            .map(|computed| {
                let op = setup.operation(computed.id);
                let mut value = json!({
                    "id": computed.id,
                    "name": computed.name,
                    "state": op.map_or("not_generated", |op| state(op, computed.fingerprint)),
                });
                match &computed.result {
                    None => {}
                    // A live tool's moves in the work coordinates
                    // (mitcad#2067).
                    Some(Ok(op)) if op.live.is_some() => {
                        let live = op.live.as_ref().expect("a live operation");
                        let (mut view, source) = Self::live_view_moves(live);
                        let mut work = None;
                        // On the sub-spindle (mitcad#2375): on the part
                        // where it was, turned round at its back.
                        if let (true, Ok(tf)) = (op.sub, &run.frame) {
                            work = Some(view.clone());
                            let back = tf.part.back_z();
                            for m in &mut view.moves {
                                if let Move::Rapid { to } | Move::Line { to, .. } = m {
                                    *to = [to[0], -to[1], back - to[2]];
                                }
                            }
                            value["sub_spindle"] = json!(true);
                        }
                        value["bounds"] = json!(view.bounds());
                        value["toolpath"] = toolpath_json(&view, moves);
                        value["live"] = json!({"side": live.side});
                        if moves {
                            value["live"]["path"] = json!(live.path);
                        }
                        value["tool"] = json!({"number": op.tool.number, "name": op.tool.name,
                                               "diameter": live.cutter.diameter});
                        value["spindle"] = json!(op.spindle);
                        value["cut_length"] = json!(live.path.cut_length());
                        value["duration"] = json!(live.path.duration(rapid));
                        Self::turn_readout_json(
                            &mut value, setup, &run, op.sub, work, source, moves,
                        );
                    }
                    Some(Ok(op)) => {
                        let (mut view, source) = Self::turn_view_moves(&op.path);
                        let mut work = None;
                        // The sub-spindle's moves on the part where it
                        // was (mitcad#2319): its Z turned round at the
                        // part's back.
                        if let (true, Ok(tf)) = (op.sub, &run.frame) {
                            work = Some(view.clone());
                            let back = tf.part.back_z();
                            for m in &mut view.moves {
                                if let Move::Rapid { to } | Move::Line { to, .. } = m {
                                    *to = [to[0], -to[1], back - to[2]];
                                }
                            }
                            value["sub_spindle"] = json!(true);
                        }
                        value["bounds"] = json!(view.bounds());
                        value["toolpath"] = toolpath_json(&view, moves);
                        if moves {
                            value["turn_path"] = json!(op.path);
                        }
                        value["tool"] = json!({"number": op.tool.number, "name": op.tool.name,
                                               "diameter": 2.0 * op.tool.nose_radius.max(0.2)});
                        value["spindle"] = json!(op.spindle);
                        value["cut_length"] = json!(op.path.cut_length());
                        value["duration"] =
                            json!(op.path.duration(rapid, |x| op.spindle.rpm_at(x)));
                        // Feeds per revolution (a thread's lead).
                        value["feed_per_revolution"] = json!(true);
                        Self::turn_readout_json(
                            &mut value, setup, &run, op.sub, work, source, moves,
                        );
                    }
                    Some(Err(e)) => value["error"] = json!(e),
                }
                value
            })
            .collect();
        let mut value = json!({
            "setup": setup.id,
            "work": Self::turn_frame_json(&run.frame),
            "operations": ops,
            "turning": true,
        });
        if moves {
            value["findings"] = match Self::turn_program(setup, &run) {
                Ok(program) => self.turn_findings(setup, &run, &program),
                Err(_) => json!([]),
            };
        }
        Ok(value)
    }

    fn turning_post_json(
        &self,
        index: usize,
        dialect: Option<&str>,
        units: Option<engine::Units>,
        selection: Option<&super::PostSelection>,
    ) -> Result<Value, ModelError> {
        let setup = &self.state().cam.setups[index];
        // The hand-over joins the main spindle's operations to the
        // sub-spindle's (mitcad#2319): such a setup is written whole.
        if selection.is_some() && setup.lathe.as_ref().is_some_and(|l| l.hand_over.is_some()) {
            return Err(invalid(
                "A setup that hands the part over to the sub-spindle is posted whole: post the \
                 setup.",
            ));
        }
        let only = selection.map(|s| s.ids.as_slice());
        let run = self.compute_turning(index, only)?;
        let id = dialect
            .map(str::to_owned)
            .or_else(|| setup.dialect.clone())
            .unwrap_or_else(|| run.machine.machine.controller.clone());
        // A post of the user's own the design keeps (mitcad#2838), refused
        // in words before anything is written when it is missing or does
        // not fit.
        let mine = self.cam_my_post(&id, true)?;
        let builtin = match &mine {
            Some(_) => None,
            None => Some(engine::turning_dialect(&id).ok_or_else(|| {
                invalid("MitCad does not write lathe G-code for that controller.")
            })?),
        };
        let mut program = Self::turn_program(setup, &run).map_err(invalid)?;
        if let Some(selection) = selection {
            program.name = selection.name.clone();
        }
        let mut settings = setup.post.settings.clone();
        if let Some(units) = units {
            settings.units = units;
        }
        let (text, control, extension, label) = match (&mine, &builtin) {
            (Some((post, _)), _) => {
                let template = post
                    .turning
                    .as_ref()
                    .ok_or_else(|| invalid("This post of your own is no turning post."))?;
                let text = engine::my_post::post_turning(&program, template, &settings)
                    .map_err(|e| invalid(e.message))?;
                (
                    text,
                    template.control,
                    post.extension().to_owned(),
                    post.name.clone(),
                )
            }
            (None, Some(post)) => {
                let text = engine::turning_post(&program, post.as_ref(), &settings)
                    .map_err(|e| invalid(e.message))?;
                (
                    text,
                    post.control(),
                    post.extension().to_owned(),
                    post.label().to_owned(),
                )
            }
            (None, None) => {
                return Err(invalid(
                    "MitCad does not write lathe G-code for that controller.",
                ));
            }
        };
        // Read back with the lathe's own codes (the sub-spindle's stop,
        // mitcad#2375) as the dialect's control reads it (mitcad#2425).
        let check = turn::check_program_as(&text, &program.mill_turn, control).map_err(|e| {
            invalid(format!(
                "The written program does not read back as meant: {}",
                e.message
            ))
        })?;
        // The manual G-code's lines (mitcad#2506): not simulated, not read
        // back; from the comment that opens each to the one that closes it.
        let manual: Vec<Value> = program
            .manual
            .iter()
            .zip(&check.manual)
            .map(|(block, [from, to])| json!({"name": block.name, "from": from, "to": to}))
            .collect();
        // The repeat post against the program last posted (mitcad#2838).
        let fields = super::PostRecordFields {
            dialect: id.clone(),
            units: settings.units,
            program: super::my_post::fingerprint("mitcad-cam-posted-program", &program),
            choices: super::my_post::fingerprint(
                "mitcad-cam-posting-choices",
                &(
                    &id,
                    &settings,
                    &run.machine.machine,
                    mine.as_ref().map(|(_, d)| &d.post),
                ),
            ),
            code: None,
        };
        let (compare, record) = self.cam_post_compare(setup.id, &text, fields);
        let mut value = json!({
            "text": text,
            "extension": extension,
            "dialect": id,
            "label": label,
            "units": settings.units,
            "cycles": check.cycles,
            "compare": compare,
            "record": record,
        });
        if !manual.is_empty() {
            value["manual"] = json!(manual);
        }
        let warnings: Vec<String> = self
            .turn_drill_warnings(setup, &run)
            .into_iter()
            .filter_map(|(id, note)| Some(format!("{}: {note}", setup.operation(id)?.name)))
            .chain(
                self.turn_hole_warnings(setup, &run)
                    .into_iter()
                    .map(|(_, message)| message),
            )
            .collect();
        if !warnings.is_empty() {
            value["warnings"] = json!(warnings);
        }
        if let Some((post, _)) = &mine {
            value["my_post"] = json!({"name": post.name, "version": post.version,
                                      "base": post.base});
        }
        if let Some(selection) = selection {
            selection.mark(&mut value);
        }
        Ok(value)
    }

    fn turn_drawn_json(
        setup: &CamSetup,
        machine: &engine::Machine,
        program: &TurningProgram,
        ids: &[u32],
    ) -> (Vec<Value>, Vec<Value>) {
        let work_z = setup.placement.map(|p| p[2]);
        let zones: Vec<Value> = ids
            .iter()
            .enumerate()
            .map(|(i, id)| {
                json!({"id": id, "zones": turn::zones_shown(machine, program, i, work_z)})
            })
            .collect();
        let turret: Vec<Value> = machine.lathe.as_ref().map_or_else(Vec::new, |lathe| {
            ids.iter()
                .enumerate()
                .filter_map(|(i, id)| {
                    let shown = turn::turret_shown(lathe, program, i)?;
                    Some(json!({"id": id, "x": shown.x, "z": shown.z, "x_axis": shown.x_axis}))
                })
                .collect()
        });
        (zones, turret)
    }

    fn turning_simulate_json(
        &self,
        index: usize,
        resolution: Option<f64>,
        tolerance: Option<f64>,
    ) -> Result<Value, ModelError> {
        let setup = &self.state().cam.setups[index];
        let run = self.compute_turning(index, None)?;
        let program = Self::turn_program(setup, &run).map_err(invalid)?;
        let tf = run.frame.as_ref().map_err(|e| invalid(e.clone()))?;
        // What the turned stock is compared with (mitcad#2766).
        let target = TurnFrame {
            part: self.turn_target_part(setup, tf),
            ..tf.clone()
        };
        let tf = &target;
        let step = resolution
            .filter(|r| r.is_finite() && *r > 0.0)
            .unwrap_or(0.05);
        let tolerance = tolerance
            .filter(|t| t.is_finite() && *t >= 0.0)
            .unwrap_or(crate::cam::simulate::REMAINING_TOLERANCE);
        // Room for the parting blade beyond the stock's back.
        let z_min = tf.stock_back.min(tf.part.back_z()) - 10.0;
        let sim = turn::simulate_turning(&tf.part, &program, z_min, step, tolerance);
        // The live tools' cuts on the face and the diameter (mitcad#2067),
        // each program operation by its id.
        let ids: Vec<u32> = run
            .operations
            .iter()
            .filter(|c| matches!(c.result, Some(Ok(_))))
            .map(|c| c.id)
            .collect();
        let live = self
            .live_simulate_json(setup, tf, &program, &ids, (z_min, step), tolerance)
            .map_err(invalid)?;
        // The whole program cut out of the bar in 3D (mitcad#2319).
        let solid = self
            .solid_simulate_json(setup, tf, &program, &ids, (z_min, step))
            .map_err(invalid)?;
        // The moves that run into the sub-spindle's body or a zone moving
        // with it, where it is as each operation cuts (mitcad#2392); those
        // of the main spindle's operations only with the work zero's
        // machine place.
        let sub_hits = turn::sub_spindle_hits(
            &run.machine.machine,
            &program,
            setup.placement.map(|p| p[2]),
        );
        // The sub-spindle as Simulate draws it (mitcad#2405): its outline
        // and where its jaws' face is as each operation (its id) cuts, on
        // the part where the view draws it; none without a body.
        let sub_spindle = run
            .machine
            .machine
            .lathe
            .as_ref()
            .filter(|l| l.axes.sub_spindle)
            .map(|l| (l, l.sub_spindle.outline()))
            .filter(|(_, outline)| !outline.is_empty())
            .map_or(Value::Null, |(lathe, outline)| {
                let work_z = setup.placement.map(|p| p[2]);
                let faces: Vec<Value> = ids
                    .iter()
                    .enumerate()
                    .map(|(i, id)| {
                        json!({"id": id,
                               "face": turn::sub_face_shown(lathe, &program, i, work_z)})
                    })
                    .collect();
                json!({"outline": outline, "operations": faces})
            });
        // The fixed zones, the zones moving with the sub-spindle and the
        // turret's body as Simulate draws them per operation (its id), and
        // the turret's body against the main chuck and the fixed zones
        // (mitcad#2412); the fixed zones and those hits only with the work
        // zero's machine place.
        let machine = &run.machine.machine;
        let (zones, turret) = Self::turn_drawn_json(setup, machine, &program, &ids);
        let turret_hits = self
            .turn_placement(setup, &run)
            .map_or_else(Vec::new, |placement| {
                turn::turret_hits(machine, &program, &placement)
            });
        Ok(json!({
            "setup": setup.id,
            "turning": true,
            "work": Self::turn_frame_json(&run.frame),
            "stock": sim.stock,
            "left": sim.left,
            "left_at": sim.left_at,
            "gouges": sim.gouges,
            "rapid_cuts": sim.rapid_cuts,
            "live": live,
            "solid": solid,
            "sub_spindle_hits": sub_hits,
            "sub_spindle": sub_spindle,
            "zones": zones,
            "turret": turret,
            "turret_hits": turret_hits,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cam::engine::{Contour, Vertex};

    fn seg(a: [f64; 2], b: [f64; 2], bulge: f64) -> Seg {
        Seg {
            a: [a[0], a[1], 0.0],
            b: [b[0], b[1], 0.0],
            bulge,
        }
    }

    #[test]
    fn the_half_section_keeps_the_work_x_side() {
        // A face line across the axis and a ball end across it.
        let segs = vec![
            seg([-10.0, 0.0], [10.0, 0.0], 0.0),
            seg([5.0, -20.0], [-5.0, -20.0], 1.0),
        ];
        let kept = half(segs);
        assert_eq!(kept.len(), 2, "{kept:?}");
        assert_eq!(kept[0].a, [0.0, 0.0, 0.0]);
        assert_eq!(kept[0].b, [10.0, 0.0, 0.0]);
        // The half circle from (5, -20) round through (0, -15) is a
        // quarter on this side.
        assert!((kept[1].bulge - (PI / 8.0).tan()).abs() < 1e-9, "{kept:?}");
        assert!(kept[1].b[0].abs() < 1e-9 && (kept[1].b[1] + 15.0).abs() < 1e-9);
    }

    #[test]
    fn a_bored_shaft_splits_into_outside_and_bore() {
        // Its half section: the face from the bore (6) out to 10, the
        // outside to Z -30, the back in to the bore, the bore back to the
        // face.
        let contour = Contour::closed(vec![
            Vertex::line(6.0, 0.0),
            Vertex::line(10.0, 0.0),
            Vertex::line(10.0, -30.0),
            Vertex::line(6.0, -30.0),
        ]);
        let (outside, inside) = split_profile(&contour).unwrap();
        let pts = |c: &[turn::PV]| c.iter().map(|v| [v.x, v.z]).collect::<Vec<_>>();
        assert_eq!(pts(&outside), vec![[6.0, 0.0], [10.0, 0.0], [10.0, -30.0]]);
        assert_eq!(pts(&inside), vec![[6.0, 0.0], [6.0, -30.0]]);
        // A solid one: no bore.
        let contour = Contour::open(vec![
            Vertex::line(0.0, -30.0),
            Vertex::line(10.0, -30.0),
            Vertex::line(10.0, 0.0),
            Vertex::line(0.0, 0.0),
        ]);
        let (outside, inside) = split_profile(&contour).unwrap();
        assert_eq!(pts(&outside), vec![[0.0, 0.0], [10.0, 0.0], [10.0, -30.0]]);
        assert!(inside.is_empty());
    }

    /// The middle of a profile's arc from `a` to `b`, as `[x, z]`, read in
    /// the profile's own convention (Z right, X up, a positive bulge
    /// counter-clockwise: the arc bulges to the right of its chord).
    fn profile_arc_middle(a: turn::PV, b: turn::PV) -> [f64; 2] {
        let (du, dv) = (b.z - a.z, b.x - a.x);
        let d = du.hypot(dv);
        let s = a.bulge * d / 2.0;
        let z = (a.z + b.z) / 2.0 + dv / d * s;
        let x = (a.x + b.x) / 2.0 - du / d * s;
        [x, z]
    }

    /// A shaft of radius 50 stepping up to 65 at Z -40 through an R15
    /// shoulder fillet about (65, -25), 80 long. In the section (radius
    /// right, Z up) the fillet turns counter-clockwise from (50, -25) to
    /// (65, -40).
    fn filleted_shaft() -> Contour {
        Contour::closed(vec![
            Vertex::line(0.0, 0.0),
            Vertex::line(50.0, 0.0),
            Vertex::new(50.0, -25.0, (PI / 8.0).tan()),
            Vertex::line(65.0, -40.0),
            Vertex::line(65.0, -80.0),
            Vertex::line(0.0, -80.0),
        ])
    }

    /// The outside's R15 fillet (GitHub mitcad/Mitcad#668): the profile's
    /// arc lies on the section's fillet, in the corner, not mirrored out
    /// of it.
    #[test]
    fn a_shoulder_fillet_keeps_its_sense_in_the_profile() {
        let (outside, inside) = split_profile(&filleted_shaft()).unwrap();
        assert!(inside.is_empty());
        let i = outside
            .iter()
            .position(|v| v.bulge != 0.0)
            .expect("the fillet is an arc");
        let (a, b) = (outside[i], outside[i + 1]);
        assert_eq!([a.x, a.z, b.x, b.z], [50.0, -25.0, 65.0, -40.0]);
        // Clockwise as the profile draws it (G2).
        assert!(a.bulge < 0.0, "{outside:?}");
        let [x, z] = profile_arc_middle(a, b);
        // On the fillet, 15 from (65, -25), and in the corner (the
        // mirrored arc's middle is at x 60.6, z -29.4).
        let r = (x - 65.0).hypot(z + 25.0);
        assert!((r - 15.0).abs() < 1e-9, "middle at x {x}, z {z}");
        assert!(x < 57.5 && z < -32.5, "middle at x {x}, z {z}");
    }

    /// The bore's fillet: a bore of radius 20 from the face to Z -30
    /// narrowing to 10 at Z -40 through an R10 fillet about (10, -30),
    /// counter-clockwise from (10, -40) to (20, -30) in the section.
    #[test]
    fn a_bore_fillet_keeps_its_sense_in_the_profile() {
        let contour = Contour::closed(vec![
            Vertex::line(20.0, 0.0),
            Vertex::line(40.0, 0.0),
            Vertex::line(40.0, -60.0),
            Vertex::line(10.0, -60.0),
            Vertex::new(10.0, -40.0, (PI / 8.0).tan()),
            Vertex::line(20.0, -30.0),
        ]);
        let (outside, inside) = split_profile(&contour).unwrap();
        let pts = |c: &[turn::PV]| c.iter().map(|v| [v.x, v.z]).collect::<Vec<_>>();
        assert_eq!(pts(&outside), vec![[20.0, 0.0], [40.0, 0.0], [40.0, -60.0]]);
        assert!(outside.iter().all(|v| v.bulge == 0.0), "{outside:?}");
        assert_eq!(
            pts(&inside),
            vec![[20.0, 0.0], [20.0, -30.0], [10.0, -40.0], [10.0, -60.0]]
        );
        // Walked from the face into the bore: from (20, -30) to (10, -40),
        // counter-clockwise as the profile draws it (G3).
        let (a, b) = (inside[1], inside[2]);
        assert!(a.bulge > 0.0, "{inside:?}");
        let [x, z] = profile_arc_middle(a, b);
        // On the fillet, 10 from (10, -30), in the material's corner at
        // (20, -40) (the mirrored arc's middle is at x 12.9, z -32.9).
        let r = (x - 10.0).hypot(z + 30.0);
        assert!((r - 10.0).abs() < 1e-9, "middle at x {x}, z {z}");
        assert!(x > 15.0 && z < -35.0, "middle at x {x}, z {z}");
    }

    /// The R15 fillet from the section through roughing and finishing to
    /// the program and the simulation (GitHub mitcad/Mitcad#668): the
    /// finishing nose's centre runs 0.8 from the fillet (its tip's arc
    /// about the fillet's centre moved by the nose radius, 14.2 round), the
    /// program writes it as G2, and the turned stock lies on the true
    /// fillet, checked against the circle itself rather than the profile.
    #[test]
    fn a_shoulder_fillet_is_turned_posted_and_simulated_as_drawn() {
        let (outside, inside) = split_profile(&filleted_shaft()).unwrap();
        let part = TurnPart {
            outside,
            inside,
            stock_radius: 67.0,
            stock_inner_radius: 0.0,
            stock_face: 0.0,
        };
        let tool = TurningTool {
            number: 1,
            offset: 0,
            name: "Turning tool".into(),
            kind: turn::TurningToolKind::Turning,
            nose_radius: 0.8,
            max_depth: 4.0,
            back_angle: None,
        };
        let roughing = turn::rough(
            &part,
            &RoughOp {
                side: TurnSide::Outside,
                depth: 2.5,
                retract: 0.5,
                allowance_x: 0.2,
                allowance_z: 0.1,
                clearance: 2.0,
                feed: 0.25,
                plunge: 0.0,
            },
            &tool,
        )
        .unwrap();
        let finishing = turn::finish(
            &part,
            &FinishOp {
                side: TurnSide::Outside,
                clearance: 2.0,
                feed: 0.1,
                plunge: 0.0,
                roughed: false,
            },
            &tool,
        )
        .unwrap();
        // The finishing arc on the fillet: about (64.2, -25.8), 14.2
        // round, clockwise, from (50, -25.8) to (64.2, -40).
        let mut at = [0.0; 2];
        let mut arc = None;
        for m in &finishing.moves {
            if let TurnMove::Arc { to, center, cw, .. } = *m
                && (center[0] - 64.2).abs() < 1e-6
                && (center[1] + 25.8).abs() < 1e-6
            {
                arc = Some((at, to, cw));
            }
            at = m.to();
        }
        let (from, to, cw) = arc.unwrap_or_else(|| panic!("{:?}", finishing.moves));
        assert!(cw, "{:?}", finishing.moves);
        for p in [from, to] {
            let r = (p[0] - 64.2).hypot(p[1] + 25.8);
            assert!((r - 14.2).abs() < 1e-6, "{p:?}");
        }
        assert!((from[0] - 50.0).abs() < 1e-6 && (from[1] + 25.8).abs() < 1e-6);
        assert!((to[0] - 64.2).abs() < 1e-6 && (to[1] + 40.0).abs() < 1e-6);

        let spindle = TurnSpindle::Css {
            surface_speed: 200.0,
            max_rpm: 3000.0,
        };
        let op = |name: &str, path: TurnPath| TurningProgramOp {
            name: name.into(),
            tool: tool.clone(),
            spindle,
            direction: Default::default(),
            coolant: Default::default(),
            path,
            live: None,
            sub: false,
        };
        let mut program = TurningProgram::new("Shaft", [80.0, 50.0]);
        program.operations = vec![op("Rough", roughing), op("Finish", finishing)];

        // The program: the arc as G2 (X a diameter, I a radius from its
        // start to its centre).
        let text = engine::turning_post(
            &program,
            &turn::FanucTurning,
            &engine::PostSettings::default(),
        )
        .unwrap();
        assert!(
            text.lines()
                .any(|l| l.starts_with("G2 X128.4 Z-40. I14.2 K0.")),
            "{text}"
        );
        for line in text.lines().filter(|l| l.contains(" I14.2 ")) {
            assert!(line.starts_with("G2 "), "{line}\n{text}");
        }

        // The turned stock on the fillet: the circle's radius at each node
        // (the mirrored arc stood up to 11 mm off it), where the fillet is
        // not yet steep enough for the nodes' spacing to show.
        let sim = turn::simulate_turning(&part, &program, -90.0, 0.05, 0.01);
        assert!(sim.gouges.is_empty(), "{:?}", sim.gouges);
        assert!(sim.rapid_cuts.is_empty(), "{:?}", sim.rapid_cuts);
        assert!(sim.left < 0.1, "{} at {:?}", sim.left, sim.left_at);
        let mut checked = 0;
        for (i, &z) in sim.stock.z.iter().enumerate() {
            if !(z > -38.0 && z < -25.5) {
                continue;
            }
            let fillet = 65.0 - (225.0 - (z + 25.0).powi(2)).sqrt();
            let outer = sim.stock.outer[i];
            assert!(
                (outer - fillet).abs() < 0.05,
                "at z {z}: turned to {outer}, the fillet at {fillet}"
            );
            checked += 1;
        }
        assert!(checked > 100, "{checked} nodes on the fillet");
    }

    /// A finish into a neck 2 mm deep with a 1 mm insert (mitcad#2503):
    /// the person reads the depths in words, never the Z; the deepest
    /// point (the wall's foot, x 13 at z -12) is the place, in the model
    /// through the work frame; the detail gives the Z to agents.
    #[test]
    fn a_too_deep_undercut_is_refused_in_words_with_its_place() {
        let part = TurnPart {
            outside: vec![
                turn::PV::new(0.0, 0.0),
                turn::PV::new(15.0, 0.0),
                turn::PV::new(15.0, -10.0),
                turn::PV::new(13.0, -12.0),
                turn::PV::new(13.0, -25.0),
                turn::PV::new(15.0, -25.0),
                turn::PV::new(15.0, -40.0),
            ],
            inside: vec![],
            stock_radius: 16.0,
            stock_inner_radius: 0.0,
            stock_face: 0.0,
        };
        let tool = TurningTool {
            number: 1,
            offset: 0,
            name: "Turning tool".into(),
            kind: turn::TurningToolKind::Turning,
            nose_radius: 0.4,
            max_depth: 1.0,
            back_angle: None,
        };
        let op = FinishOp {
            side: TurnSide::Outside,
            clearance: 2.0,
            feed: 0.1,
            plunge: 90.0,
            roughed: false,
        };
        let deep = turn::ops::too_deep(&part, &op, &tool).unwrap().unwrap();
        // The work's Z along the design's -Y, X along its X, 5 up.
        let frame = WorkFrame {
            origin: [0.0, 0.0, 5.0],
            x: [1.0, 0.0, 0.0],
            y: [0.0, 0.0, 1.0],
            z: [0.0, -1.0, 0.0],
        };
        let error = crate::notice::FeatureError::from_text(&too_deep_refusal(&frame, &deep));
        assert_eq!(
            error.message,
            "The undercut is 2 mm deep (radius), 1 mm deeper than the insert's depth of cut (1 mm): rough it first with a Turn Roughing that plunges, finish it with Don't plunge, or with an insert that cuts that deep."
        );
        assert_eq!(crate::notice::user_text_leaks(&error.message), None);
        assert_eq!(
            error.places,
            vec![crate::notice::NoticePlace::point([13.0, 12.0, 5.0])]
        );
        assert_eq!(
            error.detail,
            "The undercut at Z -12 is 2 mm deep (radius), 1 mm deeper than the insert's depth of cut (1 mm)."
        );
        // The engine refuses with the same words.
        assert_eq!(
            turn::finish(&part, &op, &tool).unwrap_err().message,
            error.message
        );
    }
}

// A finish into undercuts after the roughings before it (mitcad#2549).
#[cfg(test)]
#[path = "turning_rough_tests.rs"]
mod turning_rough_tests;
